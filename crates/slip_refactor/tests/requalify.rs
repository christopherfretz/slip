//! WP-195 (M4-R1a): requalification rule engine — ordinary lookup (R1–R4, R7,
//! R8, R12, `keep` votes, dependent interim R9), trusted-base `spelled(K, text)`
//! verification, clause-by-clause unit tests, adversarial variant probes, and
//! the 300,000-reference cost-guide benchmark (`docs/wp/WP-195.md`,
//! `docs/design/09-namespace-migration.md` §6, §8, §9.1–§9.2, §11.2–§11.3,
//! §17.4).

mod common;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

use common::migrate_driver::{
    CaseResult, TestEmptyCapture, cases_for_package, migrate_fixtures_dir, run_case,
    run_inline_case,
};
use slip_apply::Files as ApplyFiles;
use slip_digest::query::Keys;
use slip_digest::spelling::{Obligation, Spelling, check_spellings};
use slip_digest::{ReadOnly, ReadOnlyFiles};
use slip_kiln::ParseOptions;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::source::FileId;
use slip_kiln::sites::Sites;
use slip_kiln::tree::Tree;
use slip_kiln::written;
use slip_model::edits::Piece;
use slip_model::editset::SetState;
use slip_model::hash::content_digest;
use slip_model::keys::RuleTable;
use slip_model::migrate::{
    BasisLookup, BasisPartLoader, FACT_KIND_OWNERSHIP, MigrateRule, OwnershipFact, PinsPart,
    Policy, ResidentsPart, StayEntry, StayReason, StaySetPart, consult_stay_key,
};
use slip_model::transform::Ownership;
use slip_model::{Digest, Phase};
use slip_reduce::Shards;
use slip_reduce::fold::{BlobStore, FileSource, FoldOptions, fold, observers_to_remap};
use slip_refactor::relocate::{BlobSink, MigrateClaimBuilder, extract_facts, publish_facts};
use slip_refactor::requalify::{
    AliasSource, CaptureSource, CaptureStatus, Decision, DirectiveDecision, DirectiveSource,
    RequalifyEngine, UntouchedAliases, UntouchedDirectives, plan_requalify,
};

/// Cases assigned to `M4-R1a` in `INDEX.md` whose post-image ALSO requires
/// M4-M1b (WP-194) stayer wraps (`} namespace legacy { ... } namespace acme {`).
const WAITING_FOR_WRAPS: &[&str] =
    &["shape-s06-partial-spec", "hazard-07-dep-template-specialisation"];

/// WP-195 fix round 4 (N-D2 guard): until WP-194's wraps have a CLI caller,
/// the [`WAITING_FOR_WRAPS`] cases' stayers (the specialisations of a
/// dependency's template) are renamed with their block, so every row naming
/// or written in them refuses `stay_not_honoured`, pinning the block's
/// movers. [`m4_r1a_all_index_cases`] asserts these refusals;
/// `wp194_world_index_cases` (ignored) keeps the wrapped expectation.
const ND2_REFUSED: &[(&str, &[&str])] = &[
    (
        "hazard-07-dep-template-specialisation",
        &[
            "refuse(unsupported_role) a.cpp:5:15 pin legacy::Mine, legacy::g()",
            "refuse(unsupported_role) a.cpp:5:8 pin legacy::Mine, legacy::g()",
            "refuse(unsupported_role) a.cpp:8:42 pin legacy::Mine, legacy::g()",
        ],
    ),
    (
        "shape-s06-partial-spec",
        &[
            "refuse(unsupported_role) a.cpp:8:21 pin legacy::Mine, legacy::g()",
            "refuse(unsupported_role) a.cpp:8:26 pin legacy::Mine, legacy::g()",
            "refuse(unsupported_role) a.cpp:8:8 pin legacy::Mine, legacy::g()",
            "refuse(unsupported_role) a.cpp:9:28 pin legacy::Mine, legacy::g()",
            "refuse(unsupported_role) a.cpp:9:33 pin legacy::Mine, legacy::g()",
            "refuse(unsupported_role) a.cpp:9:37 pin legacy::Mine, legacy::g()",
        ],
    ),
];

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

fn assert_clang_compiles_post(res: &CaseResult, std: &str) {
    let pairs: Vec<(&str, &[u8])> =
        res.actual_post.iter().map(|(k, v)| (k.as_str(), v.as_slice())).collect();
    let tree = Tree::new(&common::work_root(), &format!("clang-{}", res.case), &pairs)
        .expect("create clang check tree");
    let root = tree.root();
    let mut tus: Vec<&String> = res
        .actual_post
        .keys()
        .filter(|k| {
            Path::new(k.as_str()).extension().is_some_and(|e| e.eq_ignore_ascii_case("cpp"))
                && !k.starts_with("dep/")
        })
        .collect();
    tus.sort();
    for tu in tus {
        let mut cmd = Command::new("clang++-19");
        cmd.arg(format!("-std={std}")).arg("-fsyntax-only").arg("-I").arg(root).arg(root.join(tu));
        if res.actual_post.keys().any(|k| k.starts_with("dep/")) {
            cmd.arg("-I").arg(root.join("dep"));
        }
        let out = cmd.output().expect("invoke clang++-19");
        assert!(
            out.status.success(),
            "{}: clang++-19 -std={std} failed on post-image {tu}:\n{}",
            res.case,
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

struct PostMemFiles(BTreeMap<Vec<u8>, Vec<u8>>);

impl ApplyFiles for PostMemFiles {
    fn read(&self, path: &[u8]) -> std::io::Result<Vec<u8>> {
        self.0.get(path).cloned().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("missing {}", String::from_utf8_lossy(path)),
            )
        })
    }
    fn identity(&self, _path: &[u8]) -> std::io::Result<Option<(u64, u64)>> {
        Ok(None)
    }
}

/// Verifies every `Piece::Spelled { key, text }` landing of `res` against the
/// post-image using the trusted base (`slip_digest::check_spellings`, `spec/verify.md` §10).
#[allow(clippy::too_many_lines)]
fn assert_spelled_obligations_hold(res: &CaseResult, std: &str, rule_val: &MigrateRule) {
    let Some(edit_set) = &res.edit_set else { return };
    if edit_set.state != SetState::Accepted {
        return;
    }
    let has_spelled =
        edit_set.edits.iter().any(|e| e.pieces.iter().any(|p| matches!(p, Piece::Spelled { .. })));
    if !has_spelled {
        return;
    }

    // Reconstruct the overlay's spelled landings on a fresh post-image tree.
    let pairs: Vec<(&str, &[u8])> =
        res.actual_post.iter().map(|(k, v)| (k.as_str(), v.as_slice())).collect();
    let post_tree = Tree::new(&common::work_root(), &format!("spelled-{}", res.case), &pairs)
        .expect("create post tree");
    let post_root = post_tree.root().to_string_lossy().into_owned();

    // Build pre-image map aligned with `edit_set.files` so `slip_apply::build` computes exact landings.
    let mut pre_by_abs = BTreeMap::new();
    let mut orig_root_prefix = String::new();
    for f in &edit_set.files {
        let p = std::str::from_utf8(&f.path).unwrap();
        if let Some(rel) = res.actual_post.keys().find(|rel| p.ends_with(&format!("/{rel}"))) {
            p[..p.len() - rel.len()].clone_into(&mut orig_root_prefix);
            break;
        }
    }
    if orig_root_prefix.is_empty() {
        return;
    }
    // Load pre-image bytes directly from `res.pre_files` so BOTH INDEX fixtures
    // AND inline cases (V1–V12, FR1 variants) execute `check_spellings` (SF5).
    for f in &edit_set.files {
        let p = std::str::from_utf8(&f.path).unwrap();
        let Some(rel) = p.strip_prefix(&orig_root_prefix) else { continue };
        let pre_bytes = res
            .pre_files
            .get(rel)
            .unwrap_or_else(|| panic!("{}: missing pre_files entry for {rel}", res.case))
            .clone();
        pre_by_abs.insert(f.path.clone(), pre_bytes);
    }
    let edit_set_id = slip_model::formats::content_id(&edit_set.to_bytes()).unwrap();
    let built = slip_apply::build(edit_set, edit_set_id, &PostMemFiles(pre_by_abs)).unwrap();

    // Identify which overlay spelling landings came from a tier-2 macro body edit:
    // `slip_digest::check_spellings` (`placed_refs`) uses `ranges::file_range_of_span`
    // (tier 0/1 only), so tier-2 `#define` body landings return `NotSeen` from
    // `check_spellings`; we verify those additionally via `ranges::spelled_range`.
    let t2_edits_exist = edit_set.edits.iter().any(|e| e.tiers & slip_model::edits::tiers::T2 != 0);
    let mut is_t2_obl: Vec<bool> = Vec::with_capacity(built.overlay.spellings.len());
    // Map obligations from original temp root to `post_root`.
    let mut obligations: Vec<Obligation> = Vec::new();
    for s in &built.overlay.spellings {
        let f = &built.overlay.files[usize::try_from(s.file).unwrap()];
        let p = std::str::from_utf8(&f.path).unwrap();
        let Some(rel) = p.strip_prefix(&orig_root_prefix) else { continue };
        let mapped_path = format!("{post_root}/{rel}").into_bytes();
        // Check if this landing's post bytes lie on a `#define` line when T2 edits exist.
        let on_define = t2_edits_exist && {
            let post_bytes = &res.actual_post[rel];
            let lo = usize::try_from(s.lo).unwrap().min(post_bytes.len());
            let line_start =
                post_bytes[..lo].iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
            post_bytes[line_start..lo].windows(7).any(|w| w == b"#define")
        };
        is_t2_obl.push(on_define);
        obligations.push(Obligation {
            file: mapped_path,
            lo: u32::try_from(s.lo).unwrap(),
            hi: u32::try_from(s.hi).unwrap(),
            key: s.key,
        });
    }
    assert!(
        !obligations.is_empty(),
        "{}: EditSet contained Piece::Spelled edits but produced 0 overlay spellings",
        res.case
    );

    let has_dep = res.actual_post.keys().any(|k| k.starts_with("dep/"));
    let ownership = Ownership {
        owned: vec![post_root.as_bytes().to_vec()],
        readonly: if has_dep { vec![format!("{post_root}/dep").into_bytes()] } else { Vec::new() },
        rebuilt: Vec::new(),
    };
    let mut extra = vec![format!("-I{post_root}")];
    if has_dep {
        extra.push(format!("-I{post_root}/dep"));
    }
    let extra_refs: Vec<&str> = extra.iter().map(String::as_str).collect();
    // `slip_digest::check_spellings` maps POST-image keys back to PRE-image
    // keys (`spec/verify.md` §2.1, §10.2), so its rule is `to -> from`.
    let verify_rule = MigrateRule { from: rule_val.to.clone(), to: rule_val.from.clone() };
    let rules = RuleTable::new(vec![verify_rule.to_key_rule()]).unwrap();

    let mut held = vec![false; obligations.len()];
    let mut tus: Vec<&String> = res
        .actual_post
        .keys()
        .filter(|k| {
            Path::new(k.as_str()).extension().is_some_and(|e| e.eq_ignore_ascii_case("cpp"))
                && !k.starts_with("dep/")
        })
        .collect();
    tus.sort();
    for tu in tus {
        let obs = post_tree.observer(tu, std, &extra_refs);
        let rules_c = rules.clone();
        let own_c = ownership.clone();
        let obs_list = obligations.clone();
        let is_t2_c = is_t2_obl.clone();
        let case_name = res.case.clone();
        let (res_vec, t2_held) = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let mut opts = ParseOptions::default();
                opts.pp_record = true;
                opts.written = true;
                let (_, r) = slip_kiln::parse_observer_with(&obs, Phase::Verify, 0, opts, |unit| {
                    let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                    let ro = ReadOnlyFiles::new(Some(&own_c), unit.sm(), &sp);
                    let input = slip_digest::Input {
                        ast: unit.ast(),
                        sm: unit.sm(),
                        subject_path: &sp,
                        inclusions: unit.inclusions(),
                    };
                    let checked = check_spellings(
                        unit,
                        &input,
                        &rules_c,
                        ReadOnly::files(&ro),
                        &[],
                        &[],
                        &obs_list,
                    );
                    let mut t2_ok = vec![false; obs_list.len()];
                    if is_t2_c.iter().any(|&b| b) {
                        let mut k =
                            Keys::with_rules(&input, &rules_c, ReadOnly::files(&ro), &[], &[]);
                        for wr in written::all_written_refs(unit) {
                            let Some((f, lo, hi)) =
                                slip_kiln::ranges::spelled_range(unit.sm(), wr.name)
                            else {
                                continue;
                            };
                            let path = sp(f);
                            let orig = written::origin(unit, wr.referent);
                            let Ok(got_key) = k.key_id(orig) else { continue };
                            for (idx, o) in obs_list.iter().enumerate() {
                                if is_t2_c[idx]
                                    && o.file == path
                                    && lo >= o.lo
                                    && hi <= o.hi
                                    && got_key == o.key
                                {
                                    t2_ok[idx] = true;
                                }
                            }
                        }
                    }
                    (checked, t2_ok)
                })
                .unwrap();
                r.unwrap()
            })
            .unwrap()
            .join()
            .unwrap();
        for (i, sp) in res_vec.into_iter().enumerate() {
            match sp {
                Spelling::Holds => held[i] = true,
                Spelling::NotSeen => {
                    if is_t2_obl[i] && t2_held[i] {
                        held[i] = true;
                    }
                }
                Spelling::Fails { found, found_name } => {
                    panic!(
                        "{case_name}: spelled obligation #{i} FAILED in {tu}: \
                         expected key {}, got {found:?} ({found_name})",
                        obligations[i].key
                    );
                }
            }
        }
    }
    for (i, &ok) in held.iter().enumerate() {
        assert!(
            ok,
            "{}: spelled obligation #{i} ({}..{} in {}) was NotSeen across all observers",
            res.case,
            obligations[i].lo,
            obligations[i].hi,
            String::from_utf8_lossy(&obligations[i].file)
        );
    }
}

/// The WP-194 world of [`WAITING_FOR_WRAPS`] (before fix round 4's N-D2
/// guard): accepted, and the image differs from the expected one by the
/// stayers' wraps only. Runs once WP-194's wraps are wired to the CLI and
/// the guard (ledger row 96) is removed.
#[test]
#[ignore = "needs WP-194 wraps (N-D2)"]
fn wp194_world_index_cases() {
    let dir = migrate_fixtures_dir();
    let mut failures = Vec::new();
    for case in WAITING_FOR_WRAPS {
        let res = run_case(&dir.join(case)).unwrap();
        wraps_only_difference(case, &res, &mut failures);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

fn wraps_only_difference(case: &str, res: &CaseResult, failures: &mut Vec<String>) {
    let set = res.edit_set.as_ref().expect("edit_set present");
    if set.state != SetState::Accepted || !res.rendered_refusals.is_empty() {
        failures.push(format!("{case} [waiting M4-M1b]: {}", res.summary()));
        return;
    }
    for diff in &res.file_diffs {
        let act = String::from_utf8_lossy(&diff.actual);
        let exp = String::from_utf8_lossy(&diff.expected);
        let strip_wraps = |s: &str| -> Vec<String> {
            s.lines()
                .filter(|l| {
                    let t = l.trim();
                    t != "} namespace legacy {" && t != "} namespace acme {"
                })
                .map(str::to_owned)
                .collect()
        };
        if strip_wraps(&act) != strip_wraps(&exp) {
            failures.push(format!(
                "{case} [waiting M4-M1b] differs beyond wraps in {}:\nACTUAL:\n{act}\nEXPECTED:\n{exp}",
                diff.rel_path
            ));
        }
    }
}

// ---------------------------------------------------------------------------
// 1. All INDEX.md M4-R1a and M4-M1a cases (with clang++-19 + check_spellings)

#[test]
fn m4_r1a_all_index_cases() {
    let dir = migrate_fixtures_dir();
    let index = dir.join("INDEX.md");
    let mut cases = cases_for_package(&index, "M4-R1a").unwrap();
    cases.sort();
    assert!(!cases.is_empty());

    let mut failures = Vec::new();
    for case in &cases {
        let res = run_case(&dir.join(case)).unwrap();
        if let Some((_, want)) = ND2_REFUSED.iter().find(|(c, _)| c == case) {
            let got: BTreeSet<&str> = res.rendered_refusals.iter().map(String::as_str).collect();
            let want: BTreeSet<&str> = want.iter().copied().collect();
            let set = res.edit_set.as_ref().expect("edit_set present");
            if set.state == SetState::Accepted || got != want {
                failures.push(format!("{case} [N-D2 refused]: {}", res.summary()));
            }
            continue;
        }
        assert!(!WAITING_FOR_WRAPS.contains(&case.as_str()), "{case}: in ND2_REFUSED");
        if !res.passed {
            let mut msg = res.summary();
            for diff in &res.file_diffs {
                let _ = write!(
                    msg,
                    "\n--- {} ACTUAL ---\n{}\n--- {} EXPECTED ---\n{}",
                    diff.rel_path,
                    String::from_utf8_lossy(&diff.actual),
                    diff.rel_path,
                    String::from_utf8_lossy(&diff.expected),
                );
            }
            failures.push(msg);
        } else if res.expected_state == "verified" {
            let std = if case.contains("cxx17") { "c++17" } else { "c++20" };
            assert_clang_compiles_post(&res, std);
            assert_spelled_obligations_hold(&res, std, &rule());
        }
    }
    assert!(
        failures.is_empty(),
        "M4-R1a case failures ({}/{}):\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n\n")
    );
    // Ruling 0 (WP-195 FR2): no row of any index case reaches a default.
    assert_eq!(slip_refactor::requalify::defaults_reached_total(), 0, "a row reached a default");
}

#[test]
fn m4_m1a_all_index_cases_now_pass_end_to_end() {
    let dir = migrate_fixtures_dir();
    let index = dir.join("INDEX.md");
    let mut cases = cases_for_package(&index, "M4-M1a").unwrap();
    cases.sort();
    assert_eq!(cases.len(), 9);

    let mut failures = Vec::new();
    for case in &cases {
        let res = run_case(&dir.join(case)).unwrap();
        if !res.passed {
            let mut msg = res.summary();
            for diff in &res.file_diffs {
                let _ = write!(
                    msg,
                    "\n--- {} ACTUAL ---\n{}\n--- {} EXPECTED ---\n{}",
                    diff.rel_path,
                    String::from_utf8_lossy(&diff.actual),
                    diff.rel_path,
                    String::from_utf8_lossy(&diff.expected),
                );
            }
            failures.push(msg);
        } else if res.expected_state == "verified" {
            assert_clang_compiles_post(&res, "c++20");
            assert_spelled_obligations_hold(&res, "c++20", &rule());
        }
    }
    assert!(
        failures.is_empty(),
        "M4-M1a case failures ({}/{}):\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n\n")
    );
}

// ---------------------------------------------------------------------------
// 2. Direct Engine Unit Tests & Test Doubles for Capture, Directives, Aliases

#[derive(Default)]
struct MapCapture {
    /// `(ident -> CaptureStatus)` applied to every file.
    status: HashMap<Vec<u8>, CaptureStatus>,
    /// Root identifiers shadowed under R10.
    shadowed: BTreeSet<Vec<u8>>,
    /// If `true`, every identifier not explicitly in `status` is `Captured`.
    default_captured: bool,
    /// Number of `capture_status` queries made.
    queries: u64,
}

impl CaptureSource for MapCapture {
    fn capture_status(&mut self, _file: &[u8], ident: &[u8]) -> Result<CaptureStatus, String> {
        self.queries += 1;
        if let Some(&s) = self.status.get(ident) {
            return Ok(s);
        }
        Ok(if self.default_captured { CaptureStatus::Captured } else { CaptureStatus::Free })
    }
    fn root_shadowed(&mut self, _file: &[u8], root_ident: &[u8]) -> Result<bool, String> {
        Ok(self.shadowed.contains(root_ident))
    }
}

struct FixedDirectives(DirectiveDecision);
impl DirectiveSource for FixedDirectives {
    fn directive_decision(&mut self, _udir_decl: DeclId) -> Result<DirectiveDecision, String> {
        Ok(self.0.clone())
    }
}

struct FixedAliases(Option<Vec<Vec<u8>>>);
impl AliasSource for FixedAliases {
    fn alias_post_target(&mut self, _alias_decl: DeclId) -> Result<Option<Vec<Vec<u8>>>, String> {
        Ok(self.0.clone())
    }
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
impl BasisPartLoader for TestStore {
    fn load_part(&self, digest: &Digest) -> Result<Vec<u8>, String> {
        self.0.get(digest).cloned().ok_or_else(|| format!("missing part {digest}"))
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

/// Helper: folds `files` with `policy_text`, then runs `plan_requalify` on `tu`
/// with custom `CaptureSource`, `DirectiveSource`, and `AliasSource`, returning
/// `(edits, pins, consulted, counters)`!
#[allow(clippy::too_many_arguments, clippy::needless_pass_by_value)]
fn run_engine_on_tu(
    tag: &str,
    rule_val: MigrateRule,
    policy_text: &str,
    files: &[(&str, &str)],
    tu: &str,
    capture: MapCapture,
    directives: DirectiveDecision,
    alias_target: Option<Vec<Vec<u8>>>,
) -> (
    slip_model::edits::Edits,
    Option<Vec<slip_model::edits::PinEntry>>,
    slip_model::migrate::Consulted,
    Vec<slip_model::Counter>,
    String,
) {
    let pairs: Vec<(&str, &[u8])> = files.iter().map(|&(k, v)| (k, v.as_bytes())).collect();
    let tree = Tree::new(&common::work_root(), tag, &pairs).unwrap();
    let root_str = tree.root().to_string_lossy().into_owned();
    let has_dep = files.iter().any(|(k, _)| k.starts_with("dep/"));
    let ownership = Ownership {
        owned: vec![root_str.as_bytes().to_vec()],
        readonly: if has_dep { vec![format!("{root_str}/dep").into_bytes()] } else { Vec::new() },
        rebuilt: Vec::new(),
    };
    let mut extra = vec![format!("-I{root_str}")];
    if has_dep {
        extra.push(format!("-I{root_str}/dep"));
    }
    let extra_refs: Vec<&str> = extra.iter().map(String::as_str).collect();
    let obs = tree.observer(tu, "c++20", &extra_refs);

    let mut store = TestStore::default();
    let obs_c = obs.clone();
    let own_c = ownership.clone();
    let r_c = rule_val.clone();
    let (mut shard0, facts) = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            slip_kiln::parse_observer_with(&obs_c, Phase::Map, 0, opts, |unit| {
                let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                extract_facts(unit, &r_c, &own_c, &sp)
            })
        })
        .unwrap()
        .join()
        .unwrap()
        .unwrap();
    shard0.facts = Some(publish_facts(&facts.unwrap().unwrap(), &mut store).unwrap());
    let mem_files = TestFiles(
        files
            .iter()
            .map(|&(k, v)| (format!("{root_str}/{k}").into_bytes(), v.as_bytes().to_vec()))
            .collect(),
    );
    let mut fopts = FoldOptions::new(rule_val.clone());
    fopts.policy = Policy::parse(policy_text).unwrap();
    let folded =
        fold(&TestShards(vec![(obs.id, shard0.to_bytes())]), &store, &mem_files, &mut fopts)
            .unwrap();

    let parts = TestStore(folded.parts_bytes.clone());
    let req_id = content_digest(tag.as_bytes());
    let obs_c = obs.clone();
    let own_c = ownership.clone();
    let r_c = rule_val.clone();
    let basis_root = folded.basis.clone();
    let mut cap = capture;
    let mut dirs = FixedDirectives(directives);
    let mut als = FixedAliases(alias_target);
    let (_, out) = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            slip_kiln::parse_observer_with(&obs_c, Phase::Map, 1, opts, |unit| {
                let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                let input = slip_digest::Input {
                    ast: unit.ast(),
                    sm: unit.sm(),
                    subject_path: &sp,
                    inclusions: unit.inclusions(),
                };
                let mut keys = Keys::new(&input);
                let mut basis = BasisLookup::new(&basis_root, &parts);
                let sites = Sites::new(unit, &own_c);
                let fref = |f: FileId| sites.file_ref(f);
                let mut builder = MigrateClaimBuilder::new();
                plan_requalify(
                    unit,
                    &r_c,
                    &own_c,
                    &mut keys,
                    &mut basis,
                    &fref,
                    &sp,
                    &mut cap,
                    &mut dirs,
                    &mut als,
                    &mut builder,
                )
                .unwrap();
                let (edits, pins, counters) = builder.finish(req_id);
                (edits, pins, basis.into_consulted(), counters)
            })
        })
        .unwrap()
        .join()
        .unwrap()
        .unwrap();
    let (edits, pins, consulted, counters) = out.unwrap();
    (edits, pins, consulted, counters, root_str)
}

fn replaced_spelled_texts(edits: &slip_model::edits::Edits) -> Vec<String> {
    edits
        .claims
        .iter()
        .filter(|c| c.stance == slip_model::edits::Stance::Replace)
        .map(|c| {
            assert_eq!(
                c.pieces.len(),
                1,
                "R12: replacement must be ONE spelled piece: {:?}",
                c.pieces
            );
            match &c.pieces[0] {
                Piece::Spelled { text, .. } => String::from_utf8(text.clone()).unwrap(),
                other => panic!("expected Piece::Spelled, got {other:?}"),
            }
        })
        .collect()
}

/// Required by WP-195.md: `engine-every-lookup-consulted` (negative stay-set
/// lookups recorded in shard section 41 `consulted` and trigger remapping).
#[test]
#[allow(clippy::too_many_lines)]
fn engine_every_lookup_consulted() {
    // Fix round 4: the stayer has its own block (one shared with a mover is
    // renamed with it until WP-194's wraps, and its row refuses: N-D2).
    let files = [(
        "a.cpp",
        "namespace legacy {\n\
         inline constexpr int stay_v = 1;\n\
         }\n\
         namespace legacy {\n\
         inline constexpr int move_v = 2;\n\
         }\n\
         constexpr int use() { return legacy::stay_v + legacy::move_v; }\n",
    )];
    let pairs: Vec<(&str, &[u8])> = files.iter().map(|&(k, v)| (k, v.as_bytes())).collect();
    let tree = Tree::new(&common::work_root(), "eng-consulted", &pairs).unwrap();
    let root_str = tree.root().to_string_lossy().into_owned();
    let ownership = Ownership {
        owned: vec![root_str.as_bytes().to_vec()],
        readonly: Vec::new(),
        rebuilt: Vec::new(),
    };
    let obs = tree.observer("a.cpp", "c++20", &[&format!("-I{root_str}")]);

    let mut store = TestStore::default();
    let obs_c = obs.clone();
    let own_c = ownership.clone();
    let r = rule();
    let (mut shard0, facts) = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            slip_kiln::parse_observer_with(&obs_c, Phase::Map, 0, opts, |unit| {
                let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                extract_facts(unit, &r, &own_c, &sp)
            })
        })
        .unwrap()
        .join()
        .unwrap()
        .unwrap();
    let obs_facts = facts.unwrap().unwrap();
    let mut key_stay = None;
    let mut key_move = None;
    for (blob, _) in obs_facts.blobs.values() {
        if let Some(pl) = blob.row(FACT_KIND_OWNERSHIP) {
            let own = OwnershipFact::from_bytes(pl).unwrap();
            for e in own.entities {
                if e.name == "legacy::stay_v" {
                    key_stay = Some(e.key);
                } else if e.name == "legacy::move_v" {
                    key_move = Some(e.key);
                }
            }
        }
    }
    let key_stay = key_stay.expect("stay_v key");
    let key_move = key_move.expect("move_v key");
    shard0.facts = Some(publish_facts(&obs_facts, &mut store).unwrap());

    let mem_files = TestFiles(
        files
            .iter()
            .map(|&(k, v)| (format!("{root_str}/{k}").into_bytes(), v.as_bytes().to_vec()))
            .collect(),
    );
    let r0_shards = TestShards(vec![(obs.id, shard0.to_bytes())]);
    let mut fopts0 = FoldOptions::new(rule());
    fopts0.policy = Policy::parse("stay legacy::stay_v").unwrap();
    let basis0 = fold(&r0_shards, &store, &mem_files, &mut fopts0).unwrap();

    // Run `plan_requalify` ALONE (not `plan_blocks`!) so we specifically prove
    // the requalify engine itself records BOTH positive and negative lookups!
    let parts0 = TestStore(basis0.parts_bytes.clone());
    let req_id = content_digest(b"eng-consulted");
    let obs_c = obs.clone();
    let own_c = ownership.clone();
    let r = rule();
    let root0 = basis0.basis.clone();
    let (_, consulted) = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            slip_kiln::parse_observer_with(&obs_c, Phase::Map, 1, opts, |unit| {
                let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                let input = slip_digest::Input {
                    ast: unit.ast(),
                    sm: unit.sm(),
                    subject_path: &sp,
                    inclusions: unit.inclusions(),
                };
                let mut keys = Keys::new(&input);
                let mut basis = BasisLookup::new(&root0, &parts0);
                let sites = Sites::new(unit, &own_c);
                let fref = |f: FileId| sites.file_ref(f);
                let mut cap = TestEmptyCapture;
                let mut dirs = UntouchedDirectives;
                let mut als = UntouchedAliases;
                let mut builder = MigrateClaimBuilder::new();
                plan_requalify(
                    unit,
                    &r,
                    &own_c,
                    &mut keys,
                    &mut basis,
                    &fref,
                    &sp,
                    &mut cap,
                    &mut dirs,
                    &mut als,
                    &mut builder,
                )
                .unwrap();
                let (_, _, counters) = builder.finish(req_id);
                (basis.into_consulted(), counters)
            })
        })
        .unwrap()
        .join()
        .unwrap()
        .unwrap();
    let (consulted, counters) = consulted.unwrap();
    assert!(
        consulted.keys.contains(&consult_stay_key(&key_stay)),
        "positive stay-set lookup for stay_v must be recorded in consulted"
    );
    assert!(
        consulted.keys.contains(&consult_stay_key(&key_move)),
        "negative stay-set lookup for move_v must be recorded in consulted"
    );
    // Verify `m4.r1a.*` counters are populated.
    let counter = |n: &str| counters.iter().find(|c| c.name == n).map_or(0, |c| c.value);
    assert!(counter("m4.r1a.references_examined") >= 2);
    assert!(counter("m4.r1a.keeps_written") >= 1);
    assert!(counter("m4.r1a.edits_written") >= 1);

    // Pinning `move_v` in round 2 MUST schedule `obs` for remapping!
    let mut fopts1 = FoldOptions::new(rule());
    fopts1.policy = Policy::parse("stay legacy::stay_v").unwrap();
    fopts1.pins = vec![key_move];
    let basis1 = fold(&r0_shards, &store, &mem_files, &mut fopts1).unwrap();
    let to_remap = observers_to_remap(
        &basis0.basis,
        &TestStore(basis0.parts_bytes),
        &basis1.basis,
        &TestStore(basis1.parts_bytes),
        &[(obs.id, consulted)],
    )
    .unwrap();
    assert_eq!(to_remap, vec![obs.id]);
}

/// Variant V1 (kills Mutation #1 "capture test applied to a name found in a
/// class scope" & Mutation #2 "an inherited member call qualified"):
/// Hostile `CaptureSource` marks EVERY identifier as `Captured`, yet EVERY
/// `LocalScope` (`Block`, `FunctionParams`, `ClassOrBase`, inherited virtual,
/// injected-class-name, `TemplateParams`, `Lambda`, `Enumeration`, `Designator`, `Label`)
/// MUST remain untouched!
#[test]
fn variant_v1_r2_0_local_scopes_immune_to_hostile_capture() {
    let files = [
        (
            "dep/dep.h",
            "#pragma once\n\
             namespace legacy {\n\
             struct Base {\n\
               virtual constexpr int virt() const { return 1; }\n\
               virtual ~Base() = default;\n\
             };\n\
             }\n",
        ),
        (
            "a.cpp",
            "#include \"dep/dep.h\"\n\
             namespace legacy {\n\
             enum class Color { Red = 1, Blue = 2 };\n\
             enum Plain { P1 = 10, P2 = P1 + 1 };\n\
             struct Pt { int x; int y; };\n\
             struct Derived : Base {\n\
               int field = 5;\n\
               constexpr int virt() const override { return 2; }\n\
               constexpr int call_inherited() const { return virt() + Base::virt() + field; }\n\
             };\n\
             template <class T>\n\
             constexpr T id(T param) {\n\
               T local = param;\n\
               auto lam = [cap = local](T lp) { return cap + lp; };\n\
               return lam(local);\n\
             }\n\
             int use_label_and_designator() {\n\
               Pt p{.x = 1, .y = 2};\n\
               int acc = p.x + p.y + static_cast<int>(Color::Red) + static_cast<int>(P2);\n\
               if (acc > 0) goto done;\n\
             done:\n\
               return acc;\n\
             }\n\
             }\n",
        ),
    ];
    let hostile = MapCapture { default_captured: true, ..Default::default() };
    let (edits, pins, _, _, _) = run_engine_on_tu(
        "v1-hostile-capture",
        rule(),
        "",
        &files,
        "a.cpp",
        hostile,
        DirectiveDecision::Untouched,
        None,
    );
    assert!(pins.is_none(), "unexpected refusals: {pins:?}");
    let reps = replaced_spelled_texts(&edits);
    // ONLY namespace-scope names (`Base` in `Derived : Base`, `Pt`, `Color`, `P2`)
    // should be qualified under hostile capture — NEVER `virt`, `field`, `T`,
    // `param`, `local`, `cap`, `lp`, `lam`, `p`, `x`, `y`, `Red`, `P1`, `done`!
    for forbidden in [
        "virt", "field", "param", "local", "cap", "lp", "lam", "done", "Red", "P1", ".x", ".y",
        "::x", "::y",
    ] {
        assert!(
            !reps.iter().any(|r| r.ends_with(forbidden) || r.contains(&format!("::{forbidden}"))),
            "R2(0) violated! Local-scope name `{forbidden}` was qualified in {reps:?}"
        );
    }
    assert!(
        reps.contains(&"::legacy::Base".to_owned()),
        "expected Base -> ::legacy::Base (R4 + R10 under hostile capture) in {reps:?}"
    );
}

/// Variant V2: R5 `MergeOnly` exemption in R2(a) & R3:
/// - `sub` marked `MergeOnly` does NOT capture namespace component `sub::f()`.
/// - `sub` marked `Captured` DOES capture `sub::f()`, forcing full path `acme::sub::f`.
/// - Class `Cls` marked `MergeOnly` IS captured (exemption is for namespaces only!).
/// - Global class `Y::X` with `Y` `Captured` becomes `::Y::X` (`09` §6.2 R3, MF4).
/// - Global function `log` with `log` `Captured` becomes `::log` (`09` §6.2 R4).
/// - R10 `root_shadowed("acme")` adds leading `::` -> `::acme::...`.
#[test]
fn variant_v2_capture_merge_only_global_and_r10() {
    let files = [(
        "a.cpp",
        "struct Y { static constexpr int X = 3; };\n\
         constexpr int log_fn(int v) { return v; }\n\
         namespace other { constexpr int val = 9; }\n\
         namespace legacy {\n\
         struct Cls { static constexpr int k = 4; };\n\
         namespace sub { constexpr int f() { return 1; } }\n\
         constexpr int g() {\n\
           return sub::f() + Cls::k + Y::X + log_fn(1) + other::val;\n\
         }\n\
         }\n",
    )];

    // Case A: `sub` is MergeOnly (namespace merge exempt -> `sub::f` KEPT!),
    // `Cls` is MergeOnly (class, NOT exempt -> `acme::Cls`!),
    // `Y`, `log_fn`, `other` are Captured -> `::Y`, `::log_fn`, `::other::val`!
    let mut cap_a = MapCapture::default();
    cap_a.status.insert(b"sub".to_vec(), CaptureStatus::MergeOnly);
    cap_a.status.insert(b"Cls".to_vec(), CaptureStatus::MergeOnly);
    cap_a.status.insert(b"Y".to_vec(), CaptureStatus::Captured);
    cap_a.status.insert(b"log_fn".to_vec(), CaptureStatus::Captured);
    cap_a.status.insert(b"other".to_vec(), CaptureStatus::Captured);
    let (edits_a, pins_a, _, _, _) = run_engine_on_tu(
        "v2-merge-only",
        rule(),
        "",
        &files,
        "a.cpp",
        cap_a,
        DirectiveDecision::Untouched,
        None,
    );
    assert!(pins_a.is_none());
    let reps_a = replaced_spelled_texts(&edits_a);
    assert!(
        !reps_a.iter().any(|r| r.ends_with("::f")),
        "MergeOnly namespace `sub::f` must be kept: {reps_a:?}"
    );
    assert!(reps_a.contains(&"acme::Cls".to_owned()), "non-namespace Cls not exempt: {reps_a:?}");
    assert!(reps_a.contains(&"::Y".to_owned()), "global class Y::X -> ::Y::X: {reps_a:?}");
    assert!(reps_a.contains(&"::log_fn".to_owned()), "global log_fn -> ::log_fn: {reps_a:?}");
    assert!(
        reps_a.contains(&"::other::val".to_owned()),
        "captured other::val -> ::other::val: {reps_a:?}"
    );

    // Case B: `sub` is Captured (not MergeOnly) AND `acme` is root-shadowed (R10)!
    let mut cap_b = MapCapture::default();
    cap_b.status.insert(b"sub".to_vec(), CaptureStatus::Captured);
    cap_b.shadowed.insert(b"acme".to_vec());
    let (edits_b, pins_b, _, _, _) = run_engine_on_tu(
        "v2-r10-shadowed",
        rule(),
        "",
        &files,
        "a.cpp",
        cap_b,
        DirectiveDecision::Untouched,
        None,
    );
    assert!(pins_b.is_none());
    let reps_b = replaced_spelled_texts(&edits_b);
    assert!(
        reps_b.contains(&"::acme::sub::f".to_owned()),
        "captured sub::f with R10 shadowed acme must become ::acme::sub::f: {reps_b:?}"
    );
}

/// Variant V3: R2(c) using-directive decisions (Untouched, Retargeted, Paired,
/// and directive in a block that moves vs stays) AND R3 alias component
/// decisions (U3 keeps alias vs retargets alias, including multi-component
/// alias target inside `namespace legacy` — regression test for dropped-count).
#[test]
fn variant_v3_r2c_directives_and_r3_aliases() {
    // Part A: R2(c) with Untouched vs Paired vs Retargeted directive.
    let files_dir = [(
        "a.cpp",
        "namespace legacy { constexpr int m = 7; }\n\
         using namespace legacy;\n\
         constexpr int use_m() { return m; }\n",
    )];
    // Untouched directive: `m` moves to `acme`, untouched `using namespace legacy;`
    // no longer reaches `m` -> R4 qualifies `m` -> `acme::m`.
    let (e_untouched, _, _, _, _) = run_engine_on_tu(
        "v3-dir-untouched",
        rule(),
        "",
        &files_dir,
        "a.cpp",
        MapCapture::default(),
        DirectiveDecision::Untouched,
        None,
    );
    assert_eq!(replaced_spelled_texts(&e_untouched), vec!["acme::m"]);

    // Paired directive (`using namespace acme;` inserted): `m` IS reached -> KEPT!
    let (e_paired, _, _, _, _) = run_engine_on_tu(
        "v3-dir-paired",
        rule(),
        "",
        &files_dir,
        "a.cpp",
        MapCapture::default(),
        DirectiveDecision::Paired(vec![b"acme".to_vec()]),
        None,
    );
    assert!(replaced_spelled_texts(&e_paired).is_empty(), "Paired directive must keep `m`");

    // Retargeted directive (`using namespace acme;`): `m` IS reached -> KEPT!
    let (e_retargeted, _, _, _, _) = run_engine_on_tu(
        "v3-dir-retargeted",
        rule(),
        "",
        &files_dir,
        "a.cpp",
        MapCapture::default(),
        DirectiveDecision::Retargeted(vec![b"acme".to_vec()]),
        None,
    );
    assert!(replaced_spelled_texts(&e_retargeted).is_empty(), "Retargeted directive must keep `m`");

    // Part B: R3 alias component (`namespace L = legacy::sub; L::Mine` inside `namespace legacy`).
    let files_alias = [(
        "a.cpp",
        "namespace legacy {\n\
         namespace sub { constexpr int Mine = 5; }\n\
         }\n\
         namespace L = legacy::sub;\n\
         namespace legacy {\n\
         constexpr int use_alias() { return L::Mine; }\n\
         }\n",
    )];
    // Alias stays at `legacy::sub` (mixed/untouched U3): `L::Mine` MUST become
    // full `acme::sub::Mine` (NEVER relative `sub::Mine`!).
    let (e_alias_stays, _, _, _, _) = run_engine_on_tu(
        "v3-alias-stays",
        rule(),
        "",
        &files_alias,
        "a.cpp",
        MapCapture::default(),
        DirectiveDecision::Untouched,
        Some(vec![b"legacy".to_vec(), b"sub".to_vec()]),
    );
    assert_eq!(
        replaced_spelled_texts(&e_alias_stays),
        vec!["acme::sub::Mine"],
        "untouched multi-component alias must be replaced by full path from root"
    );

    // Alias retargeted by U3 to `acme::sub`: `L::Mine` KEPT by R2(a)!
    let (e_alias_moved, _, _, _, _) = run_engine_on_tu(
        "v3-alias-moved",
        rule(),
        "",
        &files_alias,
        "a.cpp",
        MapCapture::default(),
        DirectiveDecision::Untouched,
        Some(vec![b"acme".to_vec(), b"sub".to_vec()]),
    );
    assert!(
        replaced_spelled_texts(&e_alias_moved).is_empty(),
        "U3-retargeted alias matching home(Mine) must keep L::Mine"
    );
}

/// Variant V4: Multi-component `--to` (`--from legacy --to acme::v2`):
/// relative `sub::f()` inside moved `namespace legacy` stays `sub::f()` under
/// R2(a), while external `legacy::sub::f()` becomes `acme::v2::sub::f()`,
/// staying `dep` becomes `legacy::sub::dep`, and moving `f` from staying ctx
/// becomes `acme::v2::sub::f`.
#[test]
fn variant_v4_multi_component_to_path() {
    let pre_dep = "#pragma once\nnamespace legacy { namespace sub { constexpr int dep = 3; } }\n";
    let pre_a = "#include \"dep/dep.h\"\n\
                 namespace legacy {\n\
                 namespace sub { constexpr int f() { return 4; } }\n\
                 constexpr int g() { return sub::f() + sub::dep; }\n\
                 }\n\
                 namespace legacy {\n\
                 constexpr int pinned() { return sub::f(); }\n\
                 }\n\
                 static_assert(legacy::g() == 7);\n\
                 static_assert(legacy::pinned() == 4);\n";
    let post_a = "#include \"dep/dep.h\"\n\
                  namespace acme::v2 {\n\
                  namespace sub { constexpr int f() { return 4; } }\n\
                  constexpr int g() { return sub::f() + legacy::sub::dep; }\n\
                  }\n\
                  namespace legacy {\n\
                  constexpr int pinned() { return acme::v2::sub::f(); }\n\
                  }\n\
                  static_assert(acme::v2::g() == 7);\n\
                  static_assert(legacy::pinned() == 4);\n";
    let r = MigrateRule::parse("legacy", "acme::v2").unwrap();
    let res = run_inline_case(
        "v4-multi-to",
        r.clone(),
        "stay legacy::pinned()",
        &[("dep/dep.h", pre_dep), ("a.cpp", pre_a)],
        &[("a.cpp", post_a)],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res.passed, "{}", res.summary());
    assert_clang_compiles_post(&res, "c++20");
    assert_spelled_obligations_hold(&res, "c++20", &r);
}

/// Variant V5 (kills Mutation #4 "A read-only reference edited"):
/// R1 per-inclusion read-only reading of an owned header:
/// - `shared.h` (owned) included ONLY through `dep/ro.h` (read-only) -> R1
///   `refuse(not_owned)` pinning `legacy::mine`.
/// - `shared.h` (owned) included BOTH directly by owned `a.cpp` AND through
///   `dep/ro.h` -> `refuse(not_owned)` wins in reduce (never silently edited!).
#[test]
fn variant_v5_r1_per_inclusion_readonly_refused() {
    let pre_shared = "constexpr int via_shared() { return legacy::mine; }\n";
    let pre_ro = "#pragma once\n#include \"shared.h\"\n";
    let pre_a = "namespace legacy { constexpr int mine = 11; }\n\
                 #include \"dep/ro.h\"\n\
                 static_assert(via_shared() == 11);\n";
    let res = run_inline_case(
        "v5-per-inc-ro",
        rule(),
        "",
        &[("shared.h", pre_shared), ("dep/ro.h", pre_ro), ("a.cpp", pre_a)],
        &[],
        "refused",
        &["refuse(not_owned) shared.h:1:37 pin legacy::mine"],
        None,
    )
    .unwrap();
    assert!(res.passed, "{}", res.summary());

    // Dual inclusion (owned direct + via read-only): refusal still wins!
    let pre_shared_unguarded = "constexpr int ro_or_own_use() { return legacy::mine; }\n";
    let pre_a_dual = "namespace legacy { constexpr int mine = 11; }\n\
                      namespace n1 {\n#include \"shared.h\"\n}\n\
                      namespace n2 {\n#include \"dep/ro.h\"\n}\n\
                      static_assert(n1::ro_or_own_use() + n2::ro_or_own_use() == 22);\n";
    let res_dual = run_inline_case(
        "v5-dual-inc-ro",
        rule(),
        "",
        &[("shared.h", pre_shared_unguarded), ("dep/ro.h", pre_ro), ("a.cpp", pre_a_dual)],
        &[],
        "refused",
        &["refuse(not_owned) shared.h:1:40 pin legacy::mine"],
        None,
    )
    .unwrap();
    assert!(res_dual.passed, "{}", res_dual.summary());
}

/// Variant V6: Unscoped enumerator inside its own enum (R2(0) kept) vs
/// outside its enum in moving code while enum stays (R4 qualifies `legacy::A`),
/// plus R7 roles (`Base`, `Redecl`, `Elaborated`, `SpecTarget`, `Designator`).
#[test]
fn variant_v6_unscoped_enum_and_r7_roles() {
    let pre_dep = "#pragma once\n\
                   namespace legacy {\n\
                   enum StayEnum { SE_A = 1, SE_B = SE_A + 1 };\n\
                   struct StayBase { static constexpr int b = 2; };\n\
                   }\n";
    let pre_a = "#include \"dep/dep.h\"\n\
                 namespace legacy {\n\
                 enum MoveEnum { ME_A = 3, ME_B = ME_A + 1 };\n\
                 struct S;\n\
                 struct S { int f; };\n\
                 template <class T> struct Box { static constexpr int v = 0; };\n\
                 struct Sub : StayBase {\n\
                   static constexpr int val() { return SE_A + ME_B; }\n\
                 };\n\
                 }\n\
                 template <> struct legacy::Box<int> { static constexpr int v = 9; };\n\
                 static_assert(legacy::Sub::val() == 5);\n\
                 static_assert(legacy::Box<int>::v == 9);\n\
                 static_assert(legacy::S{.f = 7}.f == 7);\n";
    let post_a = "#include \"dep/dep.h\"\n\
                  namespace acme {\n\
                  enum MoveEnum { ME_A = 3, ME_B = ME_A + 1 };\n\
                  struct S;\n\
                  struct S { int f; };\n\
                  template <class T> struct Box { static constexpr int v = 0; };\n\
                  struct Sub : legacy::StayBase {\n\
                    static constexpr int val() { return legacy::SE_A + ME_B; }\n\
                  };\n\
                  }\n\
                  template <> struct acme::Box<int> { static constexpr int v = 9; };\n\
                  static_assert(acme::Sub::val() == 5);\n\
                  static_assert(acme::Box<int>::v == 9);\n\
                  static_assert(acme::S{.f = 7}.f == 7);\n";
    let res = run_inline_case(
        "v6-enum-r7",
        rule(),
        "",
        &[("dep/dep.h", pre_dep), ("a.cpp", pre_a)],
        &[("a.cpp", post_a)],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res.passed, "{}", res.summary());
    assert_clang_compiles_post(&res, "c++20");
    assert_spelled_obligations_hold(&res, "c++20", &rule());
}

/// Variant V7: Inline namespace explicitly written in qualified name
/// (`legacy::v1::Mine` -> `acme::v1::Mine`) vs omitted (`legacy::Mine` -> `acme::Mine`),
/// and R4 strictly writes from root (never relative `sub::dep`, kills Mutation #3!).
#[test]
fn variant_v7_inline_ns_written_vs_omitted_and_r4_never_relative() {
    let pre_dep = "#pragma once\n\
                   namespace legacy {\n\
                   namespace sub { constexpr int dep = 8; }\n\
                   }\n";
    let pre_a = "#include \"dep/dep.h\"\n\
                 namespace legacy {\n\
                 inline namespace v1 { constexpr int Mine = 6; }\n\
                 namespace sub { constexpr int read_dep() { return dep; } }\n\
                 }\n\
                 static_assert(legacy::v1::Mine == 6);\n\
                 static_assert(legacy::Mine == 6);\n\
                 static_assert(legacy::sub::read_dep() == 8);\n";
    let post_a = "#include \"dep/dep.h\"\n\
                  namespace acme {\n\
                  inline namespace v1 { constexpr int Mine = 6; }\n\
                  namespace sub { constexpr int read_dep() { return legacy::sub::dep; } }\n\
                  }\n\
                  static_assert(acme::v1::Mine == 6);\n\
                  static_assert(acme::Mine == 6);\n\
                  static_assert(acme::sub::read_dep() == 8);\n";
    let res = run_inline_case(
        "v7-inline-and-r4",
        rule(),
        "",
        &[("dep/dep.h", pre_dep), ("a.cpp", pre_a)],
        &[("a.cpp", post_a)],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res.passed, "{}", res.summary());
    assert_clang_compiles_post(&res, "c++20");
    assert_spelled_obligations_hold(&res, "c++20", &rule());

    // R4 never-relative under a shared post-image prefix: inside `namespace legacy`
    // (which moves to `acme`), `using namespace legacy::sub;` stays untouched
    // (nominates `legacy::sub`), so `mine_in_sub` (post-image `acme::sub::mine_in_sub`)
    // fails R2(c) and R4 MUST write `acme::sub::mine_in_sub` from the root —
    // NEVER relative `sub::mine_in_sub`!
    let pre_shared = "namespace legacy {\n\
                      namespace sub { constexpr int mine_in_sub = 9; }\n\
                      }\n\
                      namespace legacy {\n\
                      using namespace legacy::sub;\n\
                      constexpr int read_sub() { return mine_in_sub; }\n\
                      }\n\
                      static_assert(legacy::read_sub() == 9);\n";
    let post_shared = "namespace acme {\n\
                       namespace sub { constexpr int mine_in_sub = 9; }\n\
                       }\n\
                       namespace acme {\n\
                       using namespace legacy::sub;\n\
                       constexpr int read_sub() { return acme::sub::mine_in_sub; }\n\
                       }\n\
                       static_assert(acme::read_sub() == 9);\n";
    let (edits, pins, _, _, _) = run_engine_on_tu(
        "v7-r4-never-relative",
        rule(),
        "",
        &[("a.cpp", pre_shared)],
        "a.cpp",
        MapCapture::default(),
        DirectiveDecision::Untouched,
        None,
    );
    // Fix round 4 (M4-R4 guard): the untouched `using namespace
    // legacy::sub;` would name nothing post-image (`legacy` is gone, so
    // `post_shared` does not compile): the directive's target refuses
    // `dangling_target`, and only it.
    let pins = pins.expect("the directive's target refuses");
    let target = u64::try_from(pre_shared.find("legacy::sub;").unwrap()).unwrap();
    assert_eq!(pins.len(), 1, "{pins:?}");
    assert!(
        matches!(pins[0].site, slip_model::edits::PinSite::Range(pl) if pl.lo == target && pl.hi == target + 11),
        "{pins:?}"
    );
    let spelled_texts = replaced_spelled_texts(&edits);
    assert!(
        spelled_texts.contains(&"acme::sub::mine_in_sub".to_owned()),
        "R4 must write full path `acme::sub::mine_in_sub` from root, never relative `sub::mine_in_sub`; got {spelled_texts:?}"
    );
    let _ = post_shared;
}

/// Variant V8: Tier-1 macro argument editable (`CALL(legacy::mine)`),
/// tier-1 stringised argument refused `pasted` (`09` §9.1), and tier-1
/// paste-operand argument refused `pasted` (`09` §9.1).
#[test]
fn variant_v8_tier1_macro_argument_editable_and_stringised_pasted_refused() {
    // Editable tier-1 argument.
    let pre_ok = "#define ADD1(x) ((x) + 1)\n\
                  namespace legacy { constexpr int mine = 4; }\n\
                  static_assert(ADD1(legacy::mine) == 5);\n";
    let post_ok = "#define ADD1(x) ((x) + 1)\n\
                   namespace acme { constexpr int mine = 4; }\n\
                   static_assert(ADD1(acme::mine) == 5);\n";
    let res_ok = run_inline_case(
        "v8-t1-ok",
        rule(),
        "",
        &[("a.cpp", pre_ok)],
        &[("a.cpp", post_ok)],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res_ok.passed, "{}", res_ok.summary());
    assert_clang_compiles_post(&res_ok, "c++20");
    assert_spelled_obligations_hold(&res_ok, "c++20", &rule());

    // Stringised tier-1 argument -> refused `pasted` until G-str lands (09 §9.1).
    let pre_str = "#define STR_AND_VAL(x) (static_cast<int>(sizeof(#x)) + (x))\n\
                   namespace legacy { constexpr int mine = 4; }\n\
                   static_assert(STR_AND_VAL(legacy::mine) > 0);\n";
    let res_str = run_inline_case(
        "v8-t1-str",
        rule(),
        "",
        &[("a.cpp", pre_str)],
        &[],
        "refused",
        &["refuse(pasted) a.cpp:3:15 pin legacy::mine"],
        None,
    )
    .unwrap();
    assert!(res_str.passed, "{}", res_str.summary());

    // Pasted name (`##`) that needs an edit: refused `pasted` before any
    // spelling is built (WP-195 FR2 ruling 4, WB6/b26; before FR2 it was
    // silently skipped). Since fix round 3 (SF-C3) its capture test, which
    // has no identifier to ask about, is judged both ways: the cause is
    // `kiln/unqualified-lookup`, the pins those of the free reading.
    let pre_paste = "#define CAT(a, b) a##b\n\
                     namespace legacy { constexpr int helper() { return 1; } }\n\
                     constexpr int helper() { return 2; }\n\
                     namespace legacy { constexpr int f() { return CAT(hel, per)(); } }\n\
                     static_assert(legacy::f() == 1);\n";
    let res_paste = run_inline_case(
        "v8-pasted-needs-edit",
        rule(),
        "stay legacy::helper()",
        &[("a.cpp", pre_paste)],
        &[],
        "refused",
        &["refuse(pasted) a.cpp:4:47 pin legacy::f()"],
        None,
    )
    .unwrap();
    assert!(res_paste.passed, "{}", res_paste.summary());
}

/// Variant V9: Tier-2 owned macro body unanimous (`#define GET() legacy::mine`
/// edited to `#define GET() acme::mine`) vs read-only macro body (tier 2r ->
/// `refuse(macro_body)` at invocation pinning `legacy::mine`).
#[test]
fn variant_v9_tier2_owned_vs_readonly_macro_body() {
    // Owned macro body unanimous edit.
    let pre_own = "#define GET_MINE() legacy::mine\n\
                   namespace legacy { constexpr int mine = 9; }\n\
                   static_assert(GET_MINE() == 9);\n";
    let post_own = "#define GET_MINE() acme::mine\n\
                    namespace acme { constexpr int mine = 9; }\n\
                    static_assert(GET_MINE() == 9);\n";
    let res_own = run_inline_case(
        "v9-t2-owned",
        rule(),
        "",
        &[("a.cpp", pre_own)],
        &[("a.cpp", post_own)],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res_own.passed, "{}", res_own.summary());
    assert_clang_compiles_post(&res_own, "c++20");
    assert_spelled_obligations_hold(&res_own, "c++20", &rule());

    // Read-only macro body (tier 2r) -> `refuse(macro_body)` at invocation!
    let pre_ro = "#pragma once\n#define RO_GET() legacy::mine\n";
    let pre_a = "namespace legacy { constexpr int mine = 9; }\n\
                 #include \"dep/m.h\"\n\
                 static_assert(RO_GET() == 9);\n";
    let res_ro = run_inline_case(
        "v9-t2r-readonly",
        rule(),
        "",
        &[("dep/m.h", pre_ro), ("a.cpp", pre_a)],
        &[],
        "refused",
        &["refuse(macro_body) a.cpp:3:15 pin legacy::mine"],
        None,
    )
    .unwrap();
    assert!(res_ro.passed, "{}", res_ro.summary());
}

/// Variant V10 (kills Mutation #6 "A dependent name that needs no edit refused"):
/// - Both template and all found-set members move -> kept (NOT refused)!
/// - Empty found set (requires-expression / ADL-only, `s08`) -> kept!
/// - Qualified dependent name whose found set moves -> `refuse(dependent)`
///   pinning ONLY the found-set mover (NOT `ctx(p)`!).
/// - Read-only template calling moving dependent found-set member -> R1 `not_owned`!
#[test]
fn variant_v10_dependent_kept_and_qualified_and_readonly() {
    // Both move + empty found set -> verified, ZERO refusals!
    let pre_ok = "namespace ext {\n\
                  struct E { int v; };\n\
                  constexpr int adl_only(E e) { return e.v; }\n\
                  }\n\
                  namespace legacy {\n\
                  struct Mine { int v; };\n\
                  constexpr int helper(Mine m) { return m.v + 1; }\n\
                  template <class T> constexpr int call_both_move(T x) { return helper(x); }\n\
                  template <class T> concept HasAdl = requires(T t) { adl_only(t); };\n\
                  }\n\
                  static_assert(legacy::call_both_move(legacy::Mine{3}) == 4);\n\
                  static_assert(legacy::HasAdl<ext::E>);\n";
    let post_ok = "namespace ext {\n\
                   struct E { int v; };\n\
                   constexpr int adl_only(E e) { return e.v; }\n\
                   }\n\
                   namespace acme {\n\
                   struct Mine { int v; };\n\
                   constexpr int helper(Mine m) { return m.v + 1; }\n\
                   template <class T> constexpr int call_both_move(T x) { return helper(x); }\n\
                   template <class T> concept HasAdl = requires(T t) { adl_only(t); };\n\
                   }\n\
                   static_assert(acme::call_both_move(acme::Mine{3}) == 4);\n\
                   static_assert(acme::HasAdl<ext::E>);\n";
    let res_ok = run_inline_case(
        "v10-dep-kept",
        rule(),
        "",
        &[("a.cpp", pre_ok)],
        &[("a.cpp", post_ok)],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res_ok.passed, "{}", res_ok.summary());
    assert_clang_compiles_post(&res_ok, "c++20");
    assert_spelled_obligations_hold(&res_ok, "c++20", &rule());

    // Qualified dependent name `legacy::helper(x)` (overload set, so Clang/Kiln
    // records an UnresolvedLookupExpr) inside moving `call`:
    // pin set must contain ONLY the overloads of `legacy::helper` (NOT `legacy::call`)!
    let pre_qual = "namespace legacy {\n\
                    struct Mine { int v; };\n\
                    constexpr int helper(Mine m) { return m.v + 1; }\n\
                    constexpr int helper(int v) { return v + 2; }\n\
                    template <class T> constexpr int call(T x) { return legacy::helper(x); }\n\
                    }\n\
                    static_assert(legacy::call(legacy::Mine{3}) == 4);\n";
    let res_qual = run_inline_case(
        "v10-dep-qual",
        rule(),
        "",
        &[("a.cpp", pre_qual)],
        &[],
        "refused",
        &["refuse(dependent) a.cpp:5:53 pin legacy::helper(legacy::Mine), legacy::helper(int)"],
        None,
    )
    .unwrap();
    assert!(res_qual.passed, "{}", res_qual.summary());

    // Read-only template calling moving overload set `legacy::helper(x)` ->
    // R1 `not_owned` (NOT `dependent`)!
    let pre_ro = "#pragma once\n\
                  template <class T> constexpr int ro_call(T x) { return legacy::helper(x); }\n";
    let pre_ro_a = "namespace legacy {\n\
                    struct Mine { int v; };\n\
                    constexpr int helper(Mine m) { return m.v + 1; }\n\
                    constexpr int helper(int v) { return v + 2; }\n\
                    }\n\
                    #include \"dep/ro.h\"\n\
                    static_assert(ro_call(legacy::Mine{3}) == 4);\n";
    let res_ro = run_inline_case(
        "v10-dep-ro",
        rule(),
        "",
        &[("dep/ro.h", pre_ro), ("a.cpp", pre_ro_a)],
        &[],
        "refused",
        &["refuse(not_owned) dep/ro.h:2:56 pin legacy::helper(legacy::Mine), legacy::helper(int)"],
        None,
    )
    .unwrap();
    assert!(res_ro.passed, "{}", res_ro.summary());
}

/// Variant V11 (kills Mutation #5 "No `keep` written at an examined site" &
/// Mutation #7 "A claim covering a fragment of a name"):
/// Asserts that:
/// 1. Every kept reference of interest writes a `keep` claim covering the WHOLE
///    written name (`legacy::sub::dep`, NOT just `dep` or `legacy`).
/// 2. Every `replace` claim is a single `Piece::Spelled` whose byte range `[lo, hi)`
///    equals the ENTIRE written name (`::legacy::sub::mine`, `legacy::sub::mine`,
///    `dep`), NEVER a fragment!
#[test]
fn variant_v11_keep_votes_and_whole_name_claims_never_fragments() {
    let pre_dep = "#pragma once\n\
                   namespace legacy { namespace sub { constexpr int dep = 1; } }\n";
    let pre_a = "#include \"dep/dep.h\"\n\
                 namespace legacy {\n\
                 namespace sub {\n\
                 constexpr int mine = 2;\n\
                 constexpr int f() { return mine + dep; }\n\
                 }\n\
                 }\n\
                 constexpr int ext() {\n\
                   return legacy::sub::dep + legacy::sub::mine + ::legacy::sub::mine;\n\
                 }\n";
    let (edits, pins, _, counters, _) = run_engine_on_tu(
        "v11-whole-name",
        rule(),
        "",
        &[("dep/dep.h", pre_dep), ("a.cpp", pre_a)],
        "a.cpp",
        MapCapture::default(),
        DirectiveDecision::Untouched,
        None,
    );
    assert!(pins.is_none());

    // Check EVERY replace claim covers the ENTIRE written name (never a fragment!).
    let mut replace_pairs: Vec<(&str, String)> = Vec::new();
    for c in edits.claims.iter().filter(|c| c.stance == slip_model::edits::Stance::Replace) {
        let orig_slice = &pre_a[c.lo as usize..c.hi as usize];
        assert_eq!(c.pieces.len(), 1);
        let Piece::Spelled { text, .. } = &c.pieces[0] else {
            panic!("expected Piece::Spelled");
        };
        replace_pairs.push((orig_slice, String::from_utf8(text.clone()).unwrap()));
    }
    assert_eq!(
        replace_pairs,
        vec![
            ("dep", "legacy::sub::dep".to_owned()),
            ("legacy::sub::mine", "acme::sub::mine".to_owned()),
            ("::legacy::sub::mine", "::acme::sub::mine".to_owned()),
        ],
        "every replace claim must cover the whole written name (never a fragment!)"
    );

    // Check EVERY kept reference of interest (`mine` in `f()`, `legacy::sub::dep` in `ext()`)
    // emits a `keep` vote covering its whole written name!
    let kept_slices: Vec<&str> = edits
        .claims
        .iter()
        .filter(|c| c.stance == slip_model::edits::Stance::Keep)
        .map(|c| &pre_a[c.lo as usize..c.hi as usize])
        .collect();
    assert!(
        kept_slices.contains(&"mine"),
        "kept `mine` in f() must write a keep vote: {kept_slices:?}"
    );
    assert!(
        kept_slices.contains(&"legacy::sub::dep"),
        "kept `legacy::sub::dep` in ext() must write a whole-name keep vote: {kept_slices:?}"
    );

    let counter = |n: &str| counters.iter().find(|c| c.name == n).map_or(0, |c| c.value);
    assert!(counter("m4.r1a.keeps_written") >= 2);
    assert_eq!(counter("m4.r1a.edits_written"), 3);
}

/// Variant V12: R2(d) `Lookup::Builtin` kept even under hostile capture, AND
/// R12 `crossing` ordering (silent when no edit needed; `refuse(crossing)` in
/// owned code when edit needed, NOT `macro_body`; R1 `not_owned` beats R12 in
/// read-only code).
#[test]
fn variant_v12_r2d_builtin_and_r12_crossing_after_r1_before_r8() {
    // 1. R2(d) Builtin (`__builtin_expect`) inside a moving namespace under hostile capture.
    let files = [(
        "a.cpp",
        "namespace legacy {\n\
         long fast(long x) { return __builtin_expect(x, 1); }\n\
         }\n",
    )];
    let hostile = MapCapture { default_captured: true, ..Default::default() };
    let (edits, pins, _, _, _) = run_engine_on_tu(
        "v12-builtin",
        rule(),
        "",
        &files,
        "a.cpp",
        hostile,
        DirectiveDecision::Untouched,
        None,
    );
    assert!(pins.is_none(), "unexpected refusal on builtin: {pins:?}");
    let reps = replaced_spelled_texts(&edits);
    assert!(
        reps.is_empty(),
        "R2(d) violated: builtin was qualified under hostile capture: {reps:?}"
    );

    // 2. R12 crossing macro: `#define QUAL(x) legacy::x`
    //    - `QUAL(stay_v)` needs NO edit -> silent (kept, NOT `crossing`)!
    //    - `QUAL(move_v)` in owned code -> `refuse(crossing)` pin `{legacy::move_v}`!
    //    - `QUAL(move_v)` in read-only code -> `refuse(not_owned)` pin `{legacy::move_v}` (R1 > R12)!
    let pre_dep = "#pragma once\nnamespace legacy { constexpr int stay_v = 1; }\n";
    let pre_a_ok = "#include \"dep/dep.h\"\n\
                    #define QUAL(x) legacy::x\n\
                    namespace legacy { constexpr int move_v = 2; }\n\
                    constexpr int ok() { return QUAL(stay_v); }\n";
    let post_a_ok = "#include \"dep/dep.h\"\n\
                     #define QUAL(x) legacy::x\n\
                     namespace acme { constexpr int move_v = 2; }\n\
                     constexpr int ok() { return QUAL(stay_v); }\n";
    let res_ok = run_inline_case(
        "v12-crossing-silent",
        rule(),
        "",
        &[("dep/dep.h", pre_dep), ("a.cpp", pre_a_ok)],
        &[("a.cpp", post_a_ok)],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res_ok.passed, "{}", res_ok.summary());
    assert_clang_compiles_post(&res_ok, "c++20");
    assert_spelled_obligations_hold(&res_ok, "c++20", &rule());

    let pre_a_owned = "#define QUAL(x) legacy::x\n\
                       namespace legacy { inline constexpr int move_v = 2; }\n\
                       constexpr int bad() { return QUAL(move_v); }\n";
    let res_owned = run_inline_case(
        "v12-crossing-owned",
        rule(),
        "",
        &[("a.cpp", pre_a_owned)],
        &[],
        "refused",
        &["refuse(crossing) a.cpp:3:30 pin legacy::move_v"],
        None,
    )
    .unwrap();
    assert!(res_owned.passed, "{}", res_owned.summary());

    let pre_ro_use = "#pragma once\n\
                      #define QUAL(x) legacy::x\n\
                      constexpr int ro_bad() { return QUAL(move_v); }\n";
    let pre_a_ro = "namespace legacy { inline constexpr int move_v = 2; }\n\
                    #include \"dep/use.h\"\n";
    let res_ro = run_inline_case(
        "v12-crossing-ro",
        rule(),
        "",
        &[("dep/use.h", pre_ro_use), ("a.cpp", pre_a_ro)],
        &[],
        "refused",
        &["refuse(not_owned) dep/use.h:3:33 pin legacy::move_v"],
        None,
    )
    .unwrap();
    assert!(res_ro.passed, "{}", res_ro.summary());
}

// ---------------------------------------------------------------------------
// 2b. Fix Round 1: WA1 + WA2 — every keep casts a vote, whatever its interest

#[test]
#[allow(clippy::too_many_lines)]
fn fr1_wa1_wa2_every_keep_casts_a_vote() {
    // WA1-1 (p20): tier-2 macro naming a local in global scope and a mover in a stayer.
    let res_p20 = run_inline_case(
        "wa1-tier2-local-vs-mover",
        rule(),
        "stay legacy::s()",
        &[(
            "a.cpp",
            "#define GETX x\n\
             namespace legacy { constexpr int x = 1; }\n\
             namespace legacy { constexpr int s() { return GETX; } }\n\
             constexpr int f() { int x = 2; return GETX; }\n\
             static_assert(legacy::s() == 1);\n\
             static_assert(f() == 2);\n",
        )],
        &[],
        "refused",
        &["refuse(contested) a.cpp:1:14 pin legacy::x"],
        None,
    )
    .unwrap();
    assert!(res_p20.passed, "{}", res_p20.summary());

    // WA1-2 (p09): tier-2 owned header expanded in moved ctx (stayer callee) and global ctx.
    let res_p09 = run_inline_case(
        "wa1-tier2-owned-header",
        rule(),
        "stay legacy::helper()",
        &[
            ("m.h", "#pragma once\n#define CALL_H helper()\n"),
            (
                "a.cpp",
                "#include \"m.h\"\n\
                 namespace legacy { constexpr int helper() { return 1; } }\n\
                 constexpr int helper() { return 2; }\n\
                 namespace legacy { constexpr int f() { return CALL_H; } }\n\
                 constexpr int k() { return CALL_H; }\n\
                 static_assert(legacy::f() == 1);\n\
                 static_assert(k() == 2);\n",
            ),
        ],
        &[],
        "refused",
        &["refuse(contested) m.h:2:16 pin legacy::f()"],
        None,
    )
    .unwrap();
    assert!(res_p09.passed, "{}", res_p09.summary());

    // WA1-3 (p10): tier-1 macro argument substituted into moved scope and global scope.
    let res_p10 = run_inline_case(
        "wa1-tier1-two-scopes",
        rule(),
        "stay legacy::helper()",
        &[(
            "a.cpp",
            "namespace legacy { constexpr int helper() { return 1; } }\n\
             constexpr int helper() { return 2; }\n\
             #define DEF(x) namespace legacy { constexpr int f() { return x; } } constexpr int g() { return x; }\n\
             DEF(helper())\n\
             static_assert(legacy::f() == 1);\n\
             static_assert(g() == 2);\n",
        )],
        &[],
        "refused",
        &["refuse(contested) a.cpp:4:5 pin legacy::f()"],
        None,
    )
    .unwrap();
    assert!(res_p10.passed, "{}", res_p10.summary());

    // WA1-4 (p11): R1 Skip on tier-2 owned macro expanded in a read-only file must cast keep!
    let res_p11 = run_inline_case(
        "wa1-tier2-readonly-expansion",
        rule(),
        "stay legacy::helper()",
        &[
            ("m.h", "#pragma once\n#define CALL_H helper()\n"),
            (
                "dep/r.h",
                "#pragma once\n#include \"m.h\"\n\
                 namespace other { constexpr int helper() { return 3; } constexpr int g() { return CALL_H; } }\n",
            ),
            (
                "a.cpp",
                "#include \"m.h\"\n\
                 namespace legacy { constexpr int helper() { return 1; } }\n\
                 #include \"dep/r.h\"\n\
                 namespace legacy { constexpr int f() { return CALL_H; } }\n\
                 static_assert(legacy::f() == 1);\n\
                 static_assert(other::g() == 3);\n",
            ),
        ],
        &[],
        "refused",
        &["refuse(contested) m.h:2:16 pin legacy::f()"],
        None,
    )
    .unwrap();
    assert!(res_p11.passed, "{}", res_p11.summary());

    // WA1-5 (adversarial variant): R1 local branch in read-only file expanding owned macro!
    let res_ro_local = run_inline_case(
        "wa1-tier2-readonly-local",
        rule(),
        "stay legacy::s()",
        &[
            ("m.h", "#pragma once\n#define GETX x\n"),
            (
                "dep/r.h",
                "#pragma once\n#include \"m.h\"\n\
                 constexpr int ro_f() { int x = 9; return GETX; }\n",
            ),
            (
                "a.cpp",
                "#include \"m.h\"\n\
                 #include \"dep/r.h\"\n\
                 namespace legacy { constexpr int x = 1; }\n\
                 namespace legacy { constexpr int s() { return GETX; } }\n\
                 static_assert(legacy::s() == 1 && ro_f() == 9);\n",
            ),
        ],
        &[],
        "refused",
        &["refuse(contested) m.h:2:14 pin legacy::x"],
        None,
    )
    .unwrap();
    assert!(res_ro_local.passed, "{}", res_ro_local.summary());

    // WA1-6 (adversarial variant): per-inclusion read-only reading of an owned header
    // casts a keep vote on the owned header bytes when included through `dep/r.h`.
    let res_per_inc = run_inline_case(
        "wa1-per-inclusion-ro-keep",
        rule(),
        "",
        &[
            ("shared.h", "constexpr int get_val() { return val; }\n"),
            (
                "dep/r.h",
                "#pragma once\n\
                 namespace other {\n\
                 constexpr int val = 42;\n\
                 #include \"shared.h\"\n\
                 }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/r.h\"\n\
                 namespace legacy { constexpr int val = 7; }\n\
                 namespace user {\n\
                 using namespace legacy;\n\
                 #include \"shared.h\"\n\
                 }\n\
                 static_assert(other::get_val() == 42);\n\
                 static_assert(user::get_val() == 7);\n",
            ),
        ],
        &[],
        "refused",
        // Fix round 4: `using namespace legacy;` would name nothing once
        // `legacy` moves (M4-R4 guard, `dangling_target`), same pin.
        &[
            "refuse(contested) shared.h:1:34 pin legacy::val",
            "refuse(unsupported_role) a.cpp:4:17 pin legacy::val",
        ],
        None,
    )
    .unwrap();
    assert!(res_per_inc.passed, "{}", res_per_inc.summary());

    // WA1-7 (positive control): two agreeing tier-2 expansions in moved functions edit cleanly.
    let res_agree = run_inline_case(
        "wa1-tier2-agreeing-expansions",
        rule(),
        "stay legacy::helper()",
        &[
            ("m.h", "#pragma once\n#define CALL_H helper()\n"),
            (
                "a.cpp",
                "#include \"m.h\"\n\
                 namespace legacy { constexpr int helper() { return 1; } }\n\
                 namespace legacy { constexpr int f1() { return CALL_H; } constexpr int f2() { return CALL_H; } }\n\
                 static_assert(legacy::f1() == 1 && legacy::f2() == 1);\n",
            ),
        ],
        &[
            ("m.h", "#pragma once\n#define CALL_H legacy::helper()\n"),
            (
                "a.cpp",
                "#include \"m.h\"\n\
                 namespace legacy { constexpr int helper() { return 1; } }\n\
                 namespace acme { constexpr int f1() { return CALL_H; } constexpr int f2() { return CALL_H; } }\n\
                 static_assert(acme::f1() == 1 && acme::f2() == 1);\n",
            ),
        ],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res_agree.passed, "{}", res_agree.summary());
    assert_clang_compiles_post(&res_agree, "c++20");
    assert_spelled_obligations_hold(&res_agree, "c++20", &rule());

    // WA2-1 (p12): two configurations — class member `Host::Mine` vs directive `legacy::Mine`.
    let res_p12 = run_inline_case(
        "wa2-two-config-local-member",
        rule(),
        "",
        &[
            (
                "h.h",
                "#pragma once\n\
                 namespace legacy { struct Mine { static constexpr int v = 1; }; }\n\
                 struct Host {\n\
                 #ifdef CFG_A\n\
                   struct Mine { static constexpr int v = 2; };\n\
                 #endif\n\
                   static constexpr int get() { using namespace legacy; return Mine::v; }\n\
                 };\n",
            ),
            ("a.cpp", "#define CFG_A 1\n#include \"h.h\"\nstatic_assert(Host::get() == 2);\n"),
            ("b.cpp", "#include \"h.h\"\nstatic_assert(Host::get() == 1);\n"),
        ],
        &[],
        "refused",
        // Fix round 4: `using namespace legacy;` would name nothing once
        // `legacy` moves (M4-R4 guard, `dangling_target`).
        &[
            "refuse(contested) h.h:7:61 pin legacy::Mine",
            "refuse(unsupported_role) h.h:7:46 pin legacy::Mine",
        ],
        Some(&[("a.cpp", &[]), ("b.cpp", &[])]),
    )
    .unwrap();
    assert!(res_p12.passed, "{}", res_p12.summary());

    // WA2-2 (p18): two configurations — global `::val` vs directive `legacy::val`.
    let res_p18 = run_inline_case(
        "wa2-two-config-global",
        rule(),
        "",
        &[
            (
                "h.h",
                "#pragma once\n\
                 namespace legacy { constexpr int val() { return 1; } }\n\
                 #ifdef CFG_A\n\
                 constexpr int val() { return 2; }\n\
                 #else\n\
                 using namespace legacy;\n\
                 #endif\n\
                 constexpr int get() { return val(); }\n",
            ),
            ("a.cpp", "#define CFG_A 1\n#include \"h.h\"\nstatic_assert(get() == 2);\n"),
            ("b.cpp", "#include \"h.h\"\nstatic_assert(get() == 1);\n"),
        ],
        &[],
        "refused",
        // Fix round 4: the dangling `using namespace legacy;` (M4-R4 guard).
        &[
            "refuse(contested) h.h:8:30 pin legacy::val()",
            "refuse(unsupported_role) h.h:6:17 pin legacy::val()",
        ],
        Some(&[("a.cpp", &[]), ("b.cpp", &[])]),
    )
    .unwrap();
    assert!(res_p18.passed, "{}", res_p18.summary());

    // WA2-3 (adversarial variant): two configurations — qualified non-`from` `ns::v`
    // (R2(a) keep) in CFG_A vs qualified mover `ns::v` (R3 replace) in CFG_B via namespace alias!
    let res_wa2_qual = run_inline_case(
        "wa2-two-config-qualified-r2a",
        rule(),
        "",
        &[
            (
                "h.h",
                "#pragma once\n\
                 namespace other { constexpr int v = 10; }\n\
                 namespace legacy { constexpr int v = 20; }\n\
                 #ifdef CFG_A\n\
                 namespace ns = other;\n\
                 #else\n\
                 namespace ns = legacy;\n\
                 #endif\n\
                 constexpr int pick() { return ns::v; }\n",
            ),
            ("a.cpp", "#define CFG_A 1\n#include \"h.h\"\nstatic_assert(pick() == 10);\n"),
            ("b.cpp", "#include \"h.h\"\nstatic_assert(pick() == 20);\n"),
        ],
        &[],
        "refused",
        // Fix round 4: `namespace ns = legacy;` dangles under CFG_B, where
        // every unit of `legacy` moves (M4-R4 guard).
        &[
            "refuse(contested) h.h:9:31 pin legacy::v",
            "refuse(unsupported_role) h.h:7:16 pin legacy::v",
        ],
        Some(&[("a.cpp", &[]), ("b.cpp", &[])]),
    )
    .unwrap();
    assert!(res_wa2_qual.passed, "{}", res_wa2_qual.summary());
}

// ---------------------------------------------------------------------------
// 2c. Fix Round 1: WA3 + SF6 + m14 — fail closed on relative directive/alias/
//     using-declaration targets in moved contexts, and kill m14

#[test]
#[allow(clippy::too_many_lines)]
fn fr1_wa3_sf6_relative_targets_and_m14() {
    // WA3-1 (p17): relative alias in moved block with `acme::sub::y = 99` in dep.
    // Must respell `S::y` -> `legacy::sub::y` (NOT silently bind `acme::sub::y`).
    let res_rel_alias = run_inline_case(
        "wa3-p17-relative-alias-moved",
        rule(),
        "stay legacy::sub::y",
        &[
            (
                "dep/a.h",
                "#pragma once\nnamespace acme { namespace sub { constexpr int y = 99; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/a.h\"\n\
                 namespace legacy { namespace sub { constexpr int y = 6; } }\n\
                 namespace legacy { namespace sub { constexpr int z = 7; } }\n\
                 namespace legacy {\n\
                 namespace S = sub;\n\
                 constexpr int f() { return S::y + S::z * 10; }\n\
                 }\n\
                 static_assert(legacy::f() == 6 + 70);\n",
            ),
        ],
        &[(
            "a.cpp",
            "#include \"dep/a.h\"\n\
             namespace legacy { namespace sub { constexpr int y = 6; } }\n\
             namespace acme { namespace sub { constexpr int z = 7; } }\n\
             namespace acme {\n\
             namespace S = sub;\n\
             constexpr int f() { return legacy::sub::y + acme::sub::z * 10; }\n\
             }\n\
             static_assert(acme::f() == 6 + 70);\n",
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res_rel_alias.passed, "{}", res_rel_alias.summary());
    assert_clang_compiles_post(&res_rel_alias, "c++20");
    assert_spelled_obligations_hold(&res_rel_alias, "c++20", &rule());

    // WA3-2 (p13): using-declaration and relative alias inside a moved block.
    let res_using_alias = run_inline_case(
        "wa3-p13-using-and-relative-alias",
        rule(),
        "stay legacy::sub::y",
        &[
            (
                "dep/d.h",
                "#pragma once\nnamespace dep { struct Thing { static constexpr int v = 5; }; }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/d.h\"\n\
                 namespace legacy { namespace sub { constexpr int y = 6; } }\n\
                 namespace legacy { namespace sub { constexpr int z = 7; } }\n\
                 namespace legacy {\n\
                 using dep::Thing;\n\
                 namespace S = sub;\n\
                 constexpr int f() { return Thing::v + S::y * 10 + S::z * 100; }\n\
                 }\n\
                 static_assert(legacy::f() == 5 + 60 + 700);\n",
            ),
        ],
        &[(
            "a.cpp",
            "#include \"dep/d.h\"\n\
             namespace legacy { namespace sub { constexpr int y = 6; } }\n\
             namespace acme { namespace sub { constexpr int z = 7; } }\n\
             namespace acme {\n\
             using dep::Thing;\n\
             namespace S = sub;\n\
             constexpr int f() { return dep::Thing::v + legacy::sub::y * 10 + acme::sub::z * 100; }\n\
             }\n\
             static_assert(acme::f() == 5 + 60 + 700);\n",
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(
        res_using_alias.passed,
        "{}\nACTUAL:\n{}",
        res_using_alias.summary(),
        String::from_utf8_lossy(&res_using_alias.actual_post["a.cpp"])
    );
    assert_clang_compiles_post(&res_using_alias, "c++20");
    assert_spelled_obligations_hold(&res_using_alias, "c++20", &rule());

    // WA3-3 (p14): relative `using namespace det;` in moved block vs qualified
    // `using namespace legacy::det;` in staying `namespace user`.
    let res_directives = run_inline_case(
        "wa3-p14-directives",
        rule(),
        "stay legacy::det::s",
        &[(
            "a.cpp",
            "namespace legacy { namespace det { constexpr int s = 1; } }\n\
             namespace legacy { namespace det { constexpr int m = 2; } }\n\
             namespace legacy {\n\
             using namespace det;\n\
             constexpr int f() { return s + m * 10; }\n\
             }\n\
             namespace user { using namespace legacy::det; constexpr int g() { return s + m * 10; } }\n\
             static_assert(legacy::f() == 21);\n\
             static_assert(user::g() == 21);\n",
        )],
        &[(
            "a.cpp",
            "namespace legacy { namespace det { constexpr int s = 1; } }\n\
             namespace acme { namespace det { constexpr int m = 2; } }\n\
             namespace acme {\n\
             using namespace det;\n\
             constexpr int f() { return legacy::det::s + acme::det::m * 10; }\n\
             }\n\
             namespace user { using namespace legacy::det; constexpr int g() { return s + acme::det::m * 10; } }\n\
             static_assert(acme::f() == 21);\n\
             static_assert(user::g() == 21);\n",
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res_directives.passed, "{}", res_directives.summary());
    assert_clang_compiles_post(&res_directives, "c++20");
    assert_spelled_obligations_hold(&res_directives, "c++20", &rule());

    // WA3-4 (adversarial variant): relative `using namespace det;` in moved block
    // with `acme::det::s = 99` in dep — silent rebind prevented!
    let res_udir_rebind = run_inline_case(
        "wa3-relative-directive-silent-rebind",
        rule(),
        "stay legacy::det::s",
        &[
            (
                "dep/a.h",
                "#pragma once\nnamespace acme { namespace det { constexpr int s = 99; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/a.h\"\n\
                 namespace legacy { namespace det { constexpr int s = 1; } }\n\
                 namespace legacy { namespace det { constexpr int m = 2; } }\n\
                 namespace legacy {\n\
                 using namespace det;\n\
                 constexpr int f() { return s + m * 10; }\n\
                 }\n\
                 static_assert(legacy::f() == 21);\n",
            ),
        ],
        &[(
            "a.cpp",
            "#include \"dep/a.h\"\n\
             namespace legacy { namespace det { constexpr int s = 1; } }\n\
             namespace acme { namespace det { constexpr int m = 2; } }\n\
             namespace acme {\n\
             using namespace det;\n\
             constexpr int f() { return legacy::det::s + acme::det::m * 10; }\n\
             }\n\
             static_assert(acme::f() == 21);\n",
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res_udir_rebind.passed, "{}", res_udir_rebind.summary());
    assert_clang_compiles_post(&res_udir_rebind, "c++20");
    assert_spelled_obligations_hold(&res_udir_rebind, "c++20", &rule());

    // WA3-5 (adversarial variant): function-local (block-scope) relative alias &
    // directive inside a moved function (including an out-of-line method definition!).
    let res_fn_local = run_inline_case(
        "wa3-fn-local-relative-alias-directive",
        rule(),
        "stay legacy::sub::y",
        &[
            (
                "dep/a.h",
                "#pragma once\nnamespace acme { namespace sub { constexpr int y = 99; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/a.h\"\n\
                 namespace legacy { namespace sub { constexpr int y = 6; } }\n\
                 namespace legacy { namespace sub { constexpr int z = 7; } }\n\
                 namespace legacy {\n\
                 struct C { static constexpr int m(); };\n\
                 constexpr int f() {\n\
                   namespace S = sub;\n\
                   using namespace sub;\n\
                   return S::y + y * 10 + z * 100;\n\
                 }\n\
                 }\n\
                 constexpr int legacy::C::m() {\n\
                   namespace S = sub;\n\
                   return S::y;\n\
                 }\n\
                 static_assert(legacy::f() == 6 + 60 + 700);\n\
                 static_assert(legacy::C::m() == 6);\n",
            ),
        ],
        &[(
            "a.cpp",
            "#include \"dep/a.h\"\n\
             namespace legacy { namespace sub { constexpr int y = 6; } }\n\
             namespace acme { namespace sub { constexpr int z = 7; } }\n\
             namespace acme {\n\
             struct C { static constexpr int m(); };\n\
             constexpr int f() {\n\
               namespace S = sub;\n\
               using namespace sub;\n\
               return legacy::sub::y + legacy::sub::y * 10 + acme::sub::z * 100;\n\
             }\n\
             }\n\
             constexpr int acme::C::m() {\n\
               namespace S = sub;\n\
               return legacy::sub::y;\n\
             }\n\
             static_assert(acme::f() == 6 + 60 + 700);\n\
             static_assert(acme::C::m() == 6);\n",
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res_fn_local.passed, "{}", res_fn_local.summary());
    assert_clang_compiles_post(&res_fn_local, "c++20");
    assert_spelled_obligations_hold(&res_fn_local, "c++20", &rule());

    // WA3-6 (adversarial variant): globally-qualified `::legacy::sub` alias and
    // using-declaration inside a moved block remain reliable and are kept!
    let res_global_in_moved = run_inline_case(
        "wa3-global-target-in-moved-block",
        rule(),
        "stay legacy::sub::y",
        &[
            (
                "dep/a.h",
                "#pragma once\nnamespace acme { namespace sub { constexpr int y = 99; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/a.h\"\n\
                 namespace legacy { namespace sub { constexpr int y = 6; } }\n\
                 namespace legacy {\n\
                 namespace S = ::legacy::sub;\n\
                 using ::legacy::sub::y;\n\
                 constexpr int f() { return S::y + y * 10; }\n\
                 }\n\
                 static_assert(legacy::f() == 66);\n",
            ),
        ],
        &[(
            "a.cpp",
            "#include \"dep/a.h\"\n\
             namespace legacy { namespace sub { constexpr int y = 6; } }\n\
             namespace acme {\n\
             namespace S = ::legacy::sub;\n\
             using ::legacy::sub::y;\n\
             constexpr int f() { return S::y + y * 10; }\n\
             }\n\
             static_assert(acme::f() == 66);\n",
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res_global_in_moved.passed, "{}", res_global_in_moved.summary());
    assert_clang_compiles_post(&res_global_in_moved, "c++20");

    // SF6: relative using-declaration `using sub::y;` inside a moved block with
    // `acme::sub::y = 99` in dep — must NOT keep `y` via `using_shadow_keeps`!
    // WP-195 FR2 ruling 1: the using-declaration is evaluated too, and
    // respelled to the namespace it named.
    let res_sf6 = run_inline_case(
        "sf6-relative-using-decl-in-moved-block",
        rule(),
        "stay legacy::sub::y",
        &[
            (
                "dep/a.h",
                "#pragma once\nnamespace acme { namespace sub { constexpr int y = 99; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/a.h\"\n\
                 namespace legacy { namespace sub { constexpr int y = 6; } }\n\
                 namespace legacy {\n\
                 using sub::y;\n\
                 constexpr int f() { return y; }\n\
                 }\n\
                 static_assert(legacy::f() == 6);\n",
            ),
        ],
        &[(
            "a.cpp",
            "#include \"dep/a.h\"\n\
             namespace legacy { namespace sub { constexpr int y = 6; } }\n\
             namespace acme {\n\
             using legacy::sub::y;\n\
             constexpr int f() { return legacy::sub::y; }\n\
             }\n\
             static_assert(acme::f() == 6);\n",
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res_sf6.passed, "{}", res_sf6.summary());
    assert_clang_compiles_post(&res_sf6, "c++20");
    assert_spelled_obligations_hold(&res_sf6, "c++20", &rule());

    // m14 killer: using-declaration in a stayer (`namespace user`) naming a
    // MOVER (`legacy::m`) vs a STAYER (`legacy::s`): `m` must be respelled to
    // `acme::m` (NOT kept by `using_shadow_keeps`), while `s` is kept!
    let res_using_mover = run_inline_case(
        "m14-using-decl-in-stayer-names-mover",
        rule(),
        "stay legacy::s",
        &[(
            "a.cpp",
            "namespace legacy { constexpr int s = 1; }\n\
             namespace legacy { constexpr int m = 42; }\n\
             namespace user {\n\
             using legacy::s;\n\
             using legacy::m;\n\
             constexpr int f() { return s + m; }\n\
             }\n\
             static_assert(user::f() == 43);\n",
        )],
        &[(
            "a.cpp",
            "namespace legacy { constexpr int s = 1; }\n\
             namespace acme { constexpr int m = 42; }\n\
             namespace user {\n\
             using legacy::s;\n\
             using acme::m;\n\
             constexpr int f() { return s + acme::m; }\n\
             }\n\
             static_assert(user::f() == 43);\n",
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res_using_mover.passed, "{}", res_using_mover.summary());
    assert_clang_compiles_post(&res_using_mover, "c++20");
    // `acme::m` is written on `return s + acme::m;` (and `s` stays unqualified); since
    // WP-195 FR2 ruling 1 the using-declaration itself is respelled `using acme::m;`.
    let post_m14 = String::from_utf8_lossy(&res_using_mover.actual_post["a.cpp"]);
    assert!(post_m14.contains("return s + acme::m;"), "m14 post: {post_m14}");

    // WA3-7 (adversarial variant): alias-to-alias chain (`S2 = S1` inside moved block,
    // where `S1 = sub` is relative inside moved block) and uneditable relative alias
    // in a read-only macro (fails closed with refusal instead of silently keeping!).
    let res_chain = run_inline_case(
        "wa3-alias-chain-moved",
        rule(),
        "stay legacy::sub::y",
        &[
            (
                "dep/a.h",
                "#pragma once\nnamespace acme { namespace sub { constexpr int y = 99; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/a.h\"\n\
                 namespace legacy { namespace sub { constexpr int y = 6; } }\n\
                 namespace legacy {\n\
                 namespace S1 = sub;\n\
                 namespace S2 = S1;\n\
                 constexpr int f() { return S2::y; }\n\
                 }\n\
                 static_assert(legacy::f() == 6);\n",
            ),
        ],
        &[(
            "a.cpp",
            "#include \"dep/a.h\"\n\
             namespace legacy { namespace sub { constexpr int y = 6; } }\n\
             namespace acme {\n\
             namespace S1 = sub;\n\
             namespace S2 = S1;\n\
             constexpr int f() { return legacy::sub::y; }\n\
             }\n\
             static_assert(acme::f() == 6);\n",
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res_chain.passed, "{}", res_chain.summary());
    assert_clang_compiles_post(&res_chain, "c++20");
    assert_spelled_obligations_hold(&res_chain, "c++20", &rule());

    let res_uneditable = run_inline_case(
        "wa3-relative-alias-in-ro-macro-refused",
        rule(),
        "stay legacy::sub::y",
        &[
            (
                "dep/m.h",
                "#pragma once\n\
                 namespace acme { namespace sub { constexpr int y = 99; } }\n\
                 #define GET_SY S::y\n",
            ),
            (
                "a.cpp",
                "#include \"dep/m.h\"\n\
                 namespace legacy { namespace sub { constexpr int y = 6; } }\n\
                 namespace legacy {\n\
                 namespace S = sub;\n\
                 constexpr int f() { return GET_SY; }\n\
                 }\n\
                 static_assert(legacy::f() == 6);\n",
            ),
        ],
        &[],
        "refused",
        &["refuse(macro_body) a.cpp:5:28 pin none"],
        None,
    )
    .unwrap();
    assert!(res_uneditable.passed, "{}", res_uneditable.summary());
}

// ---------------------------------------------------------------------------
// 2d. Fix Round 1: SF4 + Addendum N-E2 — a pin set must cure

#[test]
#[allow(clippy::too_many_lines)]
fn fr1_sf4_and_ne2_pins_must_cure() {
    // SF4-1: captured dependent names (unqualified with moving context AND
    // qualified with moving found-set member) MUST emit `pin none` per 09 §11.3!
    let files = [(
        "a.cpp",
        "namespace legacy {\n\
         struct Mine { int v; };\n\
         constexpr int helper(Mine m) { return m.v + 1; }\n\
         constexpr int helper(int v) { return v + 2; }\n\
         template <class T> constexpr int f_unqual(T x) { return helper(x); }\n\
         template <class T> constexpr int f_qual(T x) { return legacy::helper(x); }\n\
         }\n",
    )];
    let mut cap = MapCapture::default();
    cap.status.insert(b"helper".to_vec(), CaptureStatus::Captured);
    cap.status.insert(b"legacy".to_vec(), CaptureStatus::Captured);
    let (edits, pins_opt, _, _, _) = run_engine_on_tu(
        "sf4-captured-dep-pin-none",
        rule(),
        "",
        &files,
        "a.cpp",
        cap,
        DirectiveDecision::Untouched,
        None,
    );
    let refusals: Vec<_> =
        edits.claims.iter().filter(|c| c.reason == slip_model::edits::Reason::Dependent).collect();
    assert_eq!(refusals.len(), 2, "expected 2 dependent refusals, got {refusals:?}");
    let pins_list = pins_opt.expect("dependent refusals record PinEntry rows");
    assert_eq!(pins_list.len(), 2, "expected 2 pin entries, got {pins_list:?}");
    for pe in &pins_list {
        assert!(
            pe.pins.is_empty(),
            "SF4 violation: captured dependent name must have empty pin set (`pin none`), got {pe:?}"
        );
    }

    // N-E2-1: `requalify-keep-vote-two-configurations` pins `legacy::g()` (the
    // moving holder, NEVER read-only `legacy::X`), and staying `legacy::g()`
    // cures the refusal completely!
    let fixture = migrate_fixtures_dir().join("requalify-keep-vote-two-configurations");
    let r1 = run_case(&fixture).unwrap();
    assert!(r1.passed, "{}", r1.summary());
    assert_eq!(
        r1.rendered_refusals,
        BTreeSet::from(["refuse(contested) a.cpp:7:10 pin legacy::g()".to_owned()])
    );
    // Cure round: apply `stay legacy::g()` -> Accepted with zero refusals!
    let r2 = run_inline_case(
        "ne2-keep-vote-cured",
        rule(),
        "stay legacy::g()",
        &[
            ("dep/dep.h", "#pragma once\nnamespace legacy {\nconstexpr int X = 1;\n}\n"),
            (
                "a.cpp",
                "#include \"dep/dep.h\"\n\
                 namespace legacy {\n\
                 constexpr int g() {\n\
                 #ifdef LOCAL_X\n\
                   constexpr int X = 1;\n\
                 #endif\n\
                   return X;\n\
                 }\n\
                 }\n\
                 static_assert(legacy::g() == 1);\n",
            ),
        ],
        &[],
        "verified",
        &[],
        Some(&[("a.cpp", &["-DLOCAL_X"]), ("a.cpp", &[])]),
    )
    .unwrap();
    assert!(r2.passed, "N-E2 cure round failed: {}", r2.summary());
    assert_clang_compiles_post(&r2, "c++20");

    // N-E2-2: A `Replace` claim driven solely by capture on a non-moving referent
    // in a non-moving context MUST have empty `subjects` (NEVER the read-only
    // referent!), so it can never create an uncurable pin if contested.
    let files_ro = [
        ("dep/dep.h", "#pragma once\nnamespace legacy { constexpr int X = 1; }\n"),
        (
            "a.cpp",
            "#include \"dep/dep.h\"\n\
             namespace legacy { constexpr int stayer() { return X; } }\n",
        ),
    ];
    let mut cap_x = MapCapture::default();
    cap_x.status.insert(b"X".to_vec(), CaptureStatus::Captured);
    let (edits_ro, _, _, _, _) = run_engine_on_tu(
        "ne2-no-ro-subject",
        rule(),
        "stay legacy::stayer()",
        &files_ro,
        "a.cpp",
        cap_x,
        DirectiveDecision::Untouched,
        None,
    );
    let reps: Vec<_> =
        edits_ro.claims.iter().filter(|c| c.stance == slip_model::edits::Stance::Replace).collect();
    assert_eq!(reps.len(), 1, "expected 1 replace for captured X: {reps:?}");
    assert!(
        reps[0].subjects.is_empty(),
        "N-E2 violation: replace on captured stayer in staying ctx must not name read-only referent as subject: {:?}",
        reps[0].subjects
    );
}

/// SF2-2's original shape: the stayed `hook` shares `S`'s block.
const SF2_BOTH_MIXED: &str = "namespace legacy {\n\
                              struct S { int v; };\n\
                              constexpr int hook(S s) { return s.v; }\n\
                              }\n\
                              namespace legacy {\n\
                              constexpr int caller() { return hook(S{9}); }\n\
                              }\n\
                              static_assert(legacy::caller() == 9);\n";

/// [`SF2_BOTH_MIXED`] under fix round 4's N-D2 guard.
const SF2_BOTH_MIXED_ND2: &[&str] = &[
    "refuse(unsupported_role) a.cpp:3:20 pin legacy::S",
    "refuse(unsupported_role) a.cpp:3:34 pin legacy::S",
    "refuse(unsupported_role) a.cpp:3:36 pin legacy::S",
    "refuse(unsupported_role) a.cpp:6:33 pin legacy::S",
];

// ---------------------------------------------------------------------------
// 2e. Fix Round 1: SF2 (`Lookup::Both` failing R2(b), `Lookup::Adl`), SF3
//     (`REF_UNRESOLVED` and non-dependent entity `None`), m19 (dependent macro
//     keep with found-set-only interest), and SF7 (p19 conversion-function name)

#[test]
#[allow(clippy::too_many_lines)]
fn fr1_sf2_sf3_m19_and_sf7() {
    // SF2-1: `Lookup::Adl` in an owned file is judged, never silent
    // `NotApplicable`. WP-195 FR2 ruling 9: `S` and `adl_fn` move together,
    // so ADL post-image still finds the callee: kept (FR1 refused it).
    let res_adl = run_inline_case(
        "sf2-adl-named-refusal",
        rule(),
        "",
        &[(
            "a.cpp",
            "namespace legacy {\n\
             struct S { int v; };\n\
             constexpr int adl_fn(S s) { return s.v; }\n\
             }\n\
             constexpr int call_adl() { return adl_fn(legacy::S{7}); }\n\
             static_assert(call_adl() == 7);\n",
        )],
        &[(
            "a.cpp",
            "namespace acme {\n\
             struct S { int v; };\n\
             constexpr int adl_fn(S s) { return s.v; }\n\
             }\n\
             constexpr int call_adl() { return adl_fn(acme::S{7}); }\n\
             static_assert(call_adl() == 7);\n",
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res_adl.passed, "{}", res_adl.summary());

    // SF2-2: `Lookup::Both` failing R2(b) (ordinary lookup split, ADL might still find)
    // gets a named refusal (`unsupported_role`) pinning the moving side (which cures it!),
    // never silent `NotApplicable`! (Fix round 4: the stayed `hook` has its own
    // block; in `S`'s block its stay is not honoured until WP-194's wraps, below.)
    let res_both = run_inline_case(
        "sf2-both-failing-r2b-refused",
        rule(),
        "stay legacy::hook(legacy::S)",
        &[(
            "a.cpp",
            "namespace legacy { struct S { int v; }; }\n\
             namespace legacy { constexpr int hook(S s) { return s.v; } }\n\
             namespace legacy {\n\
             constexpr int caller() { return hook(S{9}); }\n\
             }\n\
             static_assert(legacy::caller() == 9);\n",
        )],
        &[],
        "refused",
        &["refuse(unsupported_role) a.cpp:4:33 pin legacy::caller()"],
        None,
    )
    .unwrap();
    assert!(res_both.passed, "{}", res_both.summary());
    // N-D2 (fix round 4): `hook` stayed in the block that `S` moves with is
    // renamed with it until WP-194's wraps, so the rows naming or written in
    // it refuse `stay_not_honoured`, pinning `S` (WP-194 world:
    // `wp194_world_honoured_stays`).
    let res_both_nd2 = run_inline_case(
        "sf2-both-mixed-block-nd2",
        rule(),
        "stay legacy::hook(legacy::S)",
        &[("a.cpp", SF2_BOTH_MIXED)],
        &[],
        "refused",
        SF2_BOTH_MIXED_ND2,
        None,
    )
    .unwrap();
    assert!(res_both_nd2.passed, "{}", res_both_nd2.summary());

    // SF2-2 cure round: staying `legacy::caller()` restores R2(b) -> Accepted!
    let res_both_cured = run_inline_case(
        "sf2-both-cured",
        rule(),
        "stay legacy::hook(legacy::S)\nstay legacy::caller()",
        &[(
            "a.cpp",
            "namespace legacy { struct S { int v; }; }\n\
             namespace legacy { constexpr int hook(S s) { return s.v; } }\n\
             namespace legacy { constexpr int caller() { return hook(S{9}); } }\n\
             static_assert(legacy::caller() == 9);\n",
        )],
        &[(
            "a.cpp",
            "namespace acme { struct S { int v; }; }\n\
             namespace legacy { constexpr int hook(acme::S s) { return s.v; } }\n\
             namespace legacy { constexpr int caller() { return hook(acme::S{9}); } }\n\
             static_assert(legacy::caller() == 9);\n",
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res_both_cured.passed, "{}", res_both_cured.summary());
    assert_clang_compiles_post(&res_both_cured, "c++20");
    assert_spelled_obligations_hold(&res_both_cured, "c++20", &rule());

    // SF3: `REF_UNRESOLVED`, and an entity of `None` without `REF_DEPENDENT`,
    // MUST produce a `Refuse(Reason::NotPlain)` with `pin none` (never a silent drop!).
    let files_sf3 = [(
        "a.cpp",
        b"namespace legacy { int ok() { return 1; } }\nint u() { return legacy::ok(); }\n"
            .as_slice(),
    )];
    let tree = Tree::new(&common::work_root(), "sf3-unresolved", &files_sf3).unwrap();
    let root_str = tree.root().to_string_lossy().into_owned();
    let ownership = Ownership {
        owned: vec![root_str.as_bytes().to_vec()],
        readonly: Vec::new(),
        rebuilt: Vec::new(),
    };
    let obs = tree.observer("a.cpp", "c++20", &[&format!("-I{root_str}")]);
    let mut store = TestStore::default();
    let (obs_c, own_c, r) = (obs.clone(), ownership.clone(), rule());
    let (mut shard0, facts) = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            slip_kiln::parse_observer_with(&obs_c, Phase::Map, 0, opts, |unit| {
                let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                extract_facts(unit, &r, &own_c, &sp)
            })
        })
        .unwrap()
        .join()
        .unwrap()
        .unwrap();
    shard0.facts = Some(publish_facts(&facts.unwrap().unwrap(), &mut store).unwrap());
    let mem_files = TestFiles(BTreeMap::from([(
        format!("{root_str}/a.cpp").into_bytes(),
        files_sf3[0].1.to_vec(),
    )]));
    let folded = fold(
        &TestShards(vec![(obs.id, shard0.to_bytes())]),
        &store,
        &mem_files,
        &mut FoldOptions::new(rule()),
    )
    .unwrap();
    let parts = TestStore(folded.parts_bytes.clone());
    let basis_root = folded.basis.clone();
    let (obs_c, own_c, r) = (obs.clone(), ownership.clone(), rule());
    let sf3_dec = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            let (_, d) = slip_kiln::parse_observer_with(&obs_c, Phase::Map, 1, opts, |unit| {
                let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                let input = slip_digest::Input {
                    ast: unit.ast(),
                    sm: unit.sm(),
                    subject_path: &sp,
                    inclusions: unit.inclusions(),
                };
                let mut keys = Keys::new(&input);
                let mut basis = BasisLookup::new(&basis_root, &parts);
                let mut cap = TestEmptyCapture;
                let mut dirs = UntouchedDirectives;
                let mut als = UntouchedAliases;
                let mut engine = RequalifyEngine::new(
                    unit, &r, &own_c, &mut keys, &mut basis, &sp, &mut cap, &mut dirs, &mut als,
                )
                .unwrap();
                let (wid, entry) = unit
                    .ast()
                    .written_refs
                    .iter()
                    .next()
                    .expect("unit has at least one written ref");
                // Direct engine check for `unresolved: true` (covers both `REF_UNRESOLVED`
                // and entity `None` without `REF_DEPENDENT` in `writer.rs`).
                let inp = slip_refactor::requalify::DependentRefInput {
                    id: wid,
                    role: written::Role::Expr,
                    name: entry.range,
                    enclosing: None,
                    unresolved: true,
                    builtin: false,
                    found_at_def: None,
                };
                engine.decide_dependent(&inp).unwrap()
            })
            .unwrap();
            d.unwrap()
        })
        .unwrap()
        .join()
        .unwrap();
    match sf3_dec {
        Decision::Refuse(refuse) => {
            assert_eq!(refuse.reason, slip_model::edits::Reason::NotPlain);
            assert!(refuse.pins.is_empty(), "unresolved refusal must have pin none: {refuse:?}");
        }
        other => {
            panic!("SF3 violation: expected Refuse(NotPlain) for unresolved ref, got {other:?}")
        }
    }

    // Also test SF3 end-to-end through `plan_requalify` on a TU containing a
    // real Kiln `REF_UNRESOLVED` entry (`unknown_ident` in a broken function).
    let files_unres =
        [("a.cpp", b"namespace legacy { int f() { return unknown_ident; } }\n".as_slice())];
    let tree_u = Tree::new(&common::work_root(), "sf3-plan-unresolved", &files_unres).unwrap();
    let root_u = tree_u.root().to_string_lossy().into_owned();
    let own_u = Ownership {
        owned: vec![root_u.as_bytes().to_vec()],
        readonly: Vec::new(),
        rebuilt: Vec::new(),
    };
    let obs_u = tree_u.observer("a.cpp", "c++20", &[&format!("-I{root_u}")]);
    let parts_u = TestStore(folded.parts_bytes.clone());
    let basis_u = folded.basis.clone();
    let r = rule();
    let unres_refusals = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            let (_, cnt) = slip_kiln::parse_observer_with(&obs_u, Phase::Map, 1, opts, |unit| {
                let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                let input = slip_digest::Input {
                    ast: unit.ast(),
                    sm: unit.sm(),
                    subject_path: &sp,
                    inclusions: unit.inclusions(),
                };
                let mut keys = Keys::new(&input);
                let mut basis = BasisLookup::new(&basis_u, &parts_u);
                let sites = Sites::new(unit, &own_u);
                let fref = |f: FileId| sites.file_ref(f);
                let mut cap = TestEmptyCapture;
                let mut dirs = UntouchedDirectives;
                let mut als = UntouchedAliases;
                let mut builder = MigrateClaimBuilder::new();
                plan_requalify(
                    unit,
                    &r,
                    &own_u,
                    &mut keys,
                    &mut basis,
                    &fref,
                    &sp,
                    &mut cap,
                    &mut dirs,
                    &mut als,
                    &mut builder,
                )
                .unwrap();
                let (edits, _, _) = builder.finish(content_digest(b"sf3"));
                edits
                    .claims
                    .into_iter()
                    .filter(|c| c.reason == slip_model::edits::Reason::NotPlain)
                    .count()
            })
            .unwrap();
            cnt.unwrap()
        })
        .unwrap()
        .join()
        .unwrap();
    assert!(
        unres_refusals >= 1,
        "SF3 violation: plan_requalify silently dropped REF_UNRESOLVED entry"
    );

    // m19 killer: a dependent name in a macro body whose interest comes ONLY
    // from the found set (`user::dep_stay` is NOT under `legacy`, while its
    // found set holds staying `legacy::helper`), contesting a moved non-template
    // expansion of the same macro!
    let res_m19 = run_inline_case(
        "m19-dep-macro-found-set-interest",
        rule(),
        "stay legacy::helper(int)",
        &[
            ("m.h", "#pragma once\n#define CALL_H(x) helper(x)\n"),
            (
                "a.cpp",
                "#include \"m.h\"\n\
                 namespace legacy { constexpr int helper(int x) { return x + 1; } }\n\
                 namespace user {\n\
                 using namespace legacy;\n\
                 template <class T> constexpr int dep_stay(T x) { return CALL_H(x); }\n\
                 }\n\
                 namespace legacy {\n\
                 constexpr int mover() { return CALL_H(5); }\n\
                 }\n\
                 static_assert(user::dep_stay(1) == 2);\n\
                 static_assert(legacy::mover() == 6);\n",
            ),
        ],
        &[],
        "refused",
        &["refuse(contested) m.h:2:19 pin legacy::mover()"],
        None,
    )
    .unwrap();
    assert!(res_m19.passed, "{}", res_m19.summary());

    // SF7 (p19): `H{}.operator Mine().v` in a stayer where `Mine` moves — must
    // rewrite cleanly to `H{}.operator acme::Mine().v` instead of over-refusing
    // as `contested`!
    let res_conv = run_inline_case(
        "sf7-p19-conversion-name",
        rule(),
        "stay legacy::H\nstay legacy::g()",
        &[(
            "a.cpp",
            "namespace legacy { struct Mine { int v = 3; }; }\n\
             namespace legacy { struct H { constexpr operator Mine() const { return {}; } }; }\n\
             namespace legacy { constexpr int g() { return H{}.operator Mine().v; } }\n\
             static_assert(legacy::g() == 3);\n",
        )],
        &[(
            "a.cpp",
            "namespace acme { struct Mine { int v = 3; }; }\n\
             namespace legacy { struct H { constexpr operator acme::Mine() const { return {}; } }; }\n\
             namespace legacy { constexpr int g() { return H{}.operator acme::Mine().v; } }\n\
             static_assert(legacy::g() == 3);\n",
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res_conv.passed, "{}", res_conv.summary());
    assert_clang_compiles_post(&res_conv, "c++20");
    assert_spelled_obligations_hold(&res_conv, "c++20", &rule());
}

// ---------------------------------------------------------------------------
// 3. Cost Guide & Vote Volume Benchmark (SF1 + WA1/WA2): real distinct refs,
//    dependent names, refusals, memory (VmRSS/VmHWM), and zero wall-clock flake

fn proc_status_kb(field: &str) -> u64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    s.lines()
        .find(|l| l.starts_with(field))
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

#[derive(Debug)]
struct CostRun {
    parse_secs: f64,
    plan_secs: f64,
    counters: slip_refactor::requalify::RequalifyCounters,
    consulted_len: usize,
    capture_queries: u64,
    claims_after_dedupe: usize,
    rss_before_kb: u64,
    rss_after_kb: u64,
    hwm_before_kb: u64,
    hwm_after_kb: u64,
}

#[allow(clippy::too_many_lines)]
fn run_synthetic_cost_tu(name: &str, groups: usize) -> CostRun {
    // Generate `groups` DISTINCT entity families covering every rule path:
    // - read-only stayer `legacy::dep_i` + read-only macro `#define RO_MV_i legacy::mv_i` (refuse macro_body)
    // - read-only function referencing mover `legacy::mv_i` (refuse not_owned, every 5th)
    // - owned mover `legacy::mv_i`, local var `loc`, member `S_i::f` (R2(0), R2(b), R3, R4)
    // - owned crossing macro `#define CROSS_i(x) legacy::x` (refuse crossing, every 4th)
    // - owned template with kept dependent name + refused dependent name (`refuse(dependent)`, every 2nd)
    let mut dep = String::from("#pragma once\nnamespace legacy {\n");
    for i in 0..groups {
        let _ = writeln!(dep, "constexpr int dep_{i} = {i};");
    }
    dep.push_str("}\n");
    for i in (0..groups).step_by(5) {
        let _ = writeln!(dep, "#define RO_MV_{i}() legacy::mv_{i}");
    }

    let mut dep_use = String::from("#pragma once\n");
    for i in (0..groups).step_by(5) {
        let _ = writeln!(dep_use, "constexpr int ro_user_{i}() {{ return legacy::mv_{i}; }}");
    }

    let mut src = String::from("#include \"dep/dep.h\"\nnamespace legacy {\n");
    for i in 0..groups {
        let _ = writeln!(src, "constexpr int mv_{i} = {};", i + 1);
    }
    src.push_str("}\n#include \"dep/use.h\"\n");
    for i in (0..groups).step_by(4) {
        let _ = writeln!(src, "#define CROSS_{i}(x) legacy::x");
    }
    src.push_str("namespace legacy {\n");
    for i in 0..groups {
        let _ = writeln!(
            src,
            "struct S_{i} {{ int m; constexpr int get() const {{ int loc = m; return loc + dep_{i} + mv_{i}; }} }};"
        );
        if i % 2 == 0 {
            let _ = writeln!(
                src,
                "constexpr int ov_{i}(int x) {{ return x + mv_{i}; }}\n\
                 constexpr int ov_{i}(long x) {{ return static_cast<int>(x) + mv_{i}; }}\n\
                 template <class T> constexpr int dep_keep_{i}(T x) {{ return ov_{i}(x); }}\n\
                 template <class T> constexpr int dep_refuse_{i}(T x) {{ return legacy::ov_{i}(x); }}"
            );
        }
    }
    src.push_str("}\n");
    for i in 0..groups {
        let _ =
            writeln!(src, "constexpr int ext_{i}() {{ return legacy::dep_{i} + legacy::mv_{i}; }}");
        if i % 4 == 0 {
            let _ = writeln!(src, "constexpr int cr_{i}() {{ return CROSS_{i}(mv_{i}); }}");
        }
        if i % 5 == 0 {
            let _ = writeln!(src, "constexpr int rm_{i}() {{ return RO_MV_{i}(); }}");
        }
    }

    let pairs = [
        ("dep/dep.h", dep.as_bytes()),
        ("dep/use.h", dep_use.as_bytes()),
        ("a.cpp", src.as_bytes()),
    ];
    let tree = Tree::new(&common::work_root(), name, &pairs).unwrap();
    let root_str = tree.root().to_string_lossy().into_owned();
    let ownership = Ownership {
        owned: vec![root_str.as_bytes().to_vec()],
        readonly: vec![format!("{root_str}/dep").into_bytes()],
        rebuilt: Vec::new(),
    };
    let obs =
        tree.observer("a.cpp", "c++20", &[&format!("-I{root_str}"), &format!("-I{root_str}/dep")]);

    let mut store = TestStore::default();
    let (obs_c, own_c, r) = (obs.clone(), ownership.clone(), rule());
    let (mut shard0, facts) = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            slip_kiln::parse_observer_with(&obs_c, Phase::Map, 0, opts, |unit| {
                let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                extract_facts(unit, &r, &own_c, &sp)
            })
        })
        .unwrap()
        .join()
        .unwrap()
        .unwrap();
    shard0.facts = Some(publish_facts(&facts.unwrap().unwrap(), &mut store).unwrap());
    let mem_files = TestFiles(
        [("dep/dep.h", dep.as_str()), ("dep/use.h", dep_use.as_str()), ("a.cpp", src.as_str())]
            .iter()
            .map(|&(k, v)| (format!("{root_str}/{k}").into_bytes(), v.as_bytes().to_vec()))
            .collect(),
    );
    let folded = fold(
        &TestShards(vec![(obs.id, shard0.to_bytes())]),
        &store,
        &mem_files,
        &mut FoldOptions::new(rule()),
    )
    .unwrap();

    // Pad stay set with 10,000 sorted synthetic entries (proves O(log S) binary search).
    let mut stay_part =
        StaySetPart::from_bytes(&folded.parts_bytes[&folded.basis.stay_set]).unwrap();
    for i in 0u64..10_000 {
        let k = content_digest(&format!("synthetic-stay-{i}").into_bytes());
        stay_part.entries.push(StayEntry { key: k, reasons: vec![StayReason::S1Dependency] });
    }
    stay_part.entries.sort_by_key(|e| e.key);
    stay_part.entries.dedup_by_key(|e| e.key);
    let stay_bytes = stay_part.to_bytes();
    let stay_digest = content_digest(&stay_bytes);
    let mut parts_map = folded.parts_bytes.clone();
    parts_map.insert(stay_digest, stay_bytes);
    let mut basis_root = folded.basis.clone();
    basis_root.stay_set = stay_digest;
    let _ = (ResidentsPart::default(), PinsPart::default());
    let parts = TestStore(parts_map);

    let (obs_c, own_c, r) = (obs.clone(), ownership.clone(), rule());
    std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            let t_parse = Instant::now();
            let (_, out) = slip_kiln::parse_observer_with(&obs_c, Phase::Map, 1, opts, |unit| {
                let parse_secs = t_parse.elapsed().as_secs_f64();
                let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                let input = slip_digest::Input {
                    ast: unit.ast(),
                    sm: unit.sm(),
                    subject_path: &sp,
                    inclusions: unit.inclusions(),
                };
                let mut keys = Keys::new(&input);
                let mut basis = BasisLookup::new(&basis_root, &parts);
                let sites = Sites::new(unit, &own_c);
                let fref = |f: FileId| sites.file_ref(f);
                let mut cap = MapCapture::default();
                let mut dirs = UntouchedDirectives;
                let mut als = UntouchedAliases;
                let mut builder = MigrateClaimBuilder::new();

                let rss_before_kb = proc_status_kb("VmRSS:");
                let hwm_before_kb = proc_status_kb("VmHWM:");
                let t_plan = Instant::now();
                let counters = plan_requalify(
                    unit,
                    &r,
                    &own_c,
                    &mut keys,
                    &mut basis,
                    &fref,
                    &sp,
                    &mut cap,
                    &mut dirs,
                    &mut als,
                    &mut builder,
                )
                .unwrap();
                let plan_secs = t_plan.elapsed().as_secs_f64();
                let rss_after_kb = proc_status_kb("VmRSS:");
                let hwm_after_kb = proc_status_kb("VmHWM:");
                let (edits, _, _) = builder.finish(content_digest(b"cost"));
                let consulted_len = basis.into_consulted().keys.len();

                CostRun {
                    parse_secs,
                    plan_secs,
                    counters,
                    consulted_len,
                    capture_queries: cap.queries,
                    claims_after_dedupe: edits.claims.len(),
                    rss_before_kb,
                    rss_after_kb,
                    hwm_before_kb,
                    hwm_after_kb,
                }
            })
            .unwrap();
            out.unwrap()
        })
        .unwrap()
        .join()
        .unwrap()
}

#[test]
fn cost_guide_real_distinct_refs_and_memory_and_votes() {
    // SF1: Measure real distinct references, refusals, dependent names, memory,
    // and vote volume across two problem sizes (100 vs 400 distinct entity groups;
    // 4x scale) with a 10,000-entry sorted stay set. Uses count-based work
    // bounds and parse-relative timing (NO absolute wall-clock flake!).
    let small = run_synthetic_cost_tu("cost-small", 100);
    let large = run_synthetic_cost_tu("cost-large", 400);

    let rss_delta_kb = large.rss_after_kb.saturating_sub(large.rss_before_kb);
    let hwm_delta_kb = large.hwm_after_kb.saturating_sub(large.hwm_before_kb);
    let plan_vs_parse = large.plan_secs / large.parse_secs.max(1e-6);
    let consulted_scale = f64::from(u32::try_from(large.consulted_len).unwrap())
        / f64::from(u32::try_from(small.consulted_len.max(1)).unwrap());
    let capture_per_ref = f64::from(u32::try_from(large.capture_queries).unwrap())
        / f64::from(u32::try_from(large.counters.references_examined.max(1)).unwrap());

    eprintln!(
        "SF1 cost_guide (small=100 groups): refs={} dep={} keeps={} edits={} refusals={} \
         consulted={} capture_q={} claims={} parse={:.1}ms plan={:.1}ms",
        small.counters.references_examined,
        small.counters.dependents_examined,
        small.counters.keeps_written,
        small.counters.edits_written,
        small.counters.refusals_written,
        small.consulted_len,
        small.capture_queries,
        small.claims_after_dedupe,
        small.parse_secs * 1e3,
        small.plan_secs * 1e3,
    );
    eprintln!(
        "SF1 cost_guide (large=400 groups): refs={} dep={} keeps={} edits={} refusals={} \
         consulted={} capture_q={} claims={} parse={:.1}ms plan={:.1}ms (plan/parse={:.2}x) \
         VmRSS={}->{}kB (+{}kB) VmHWM={}->{}kB (+{}kB) consulted_4x_ratio={:.2}",
        large.counters.references_examined,
        large.counters.dependents_examined,
        large.counters.keeps_written,
        large.counters.edits_written,
        large.counters.refusals_written,
        large.consulted_len,
        large.capture_queries,
        large.claims_after_dedupe,
        large.parse_secs * 1e3,
        large.plan_secs * 1e3,
        plan_vs_parse,
        large.rss_before_kb,
        large.rss_after_kb,
        rss_delta_kb,
        large.hwm_before_kb,
        large.hwm_after_kb,
        hwm_delta_kb,
        consulted_scale,
    );

    // 1. Real distinct workload coverage (no cycling of 20 cached refs!).
    assert!(
        large.counters.references_examined >= 3_500,
        "expected >= 3500 distinct refs, got {}",
        large.counters.references_examined
    );
    assert!(
        large.counters.dependents_examined >= 400,
        "expected >= 400 distinct dependent names, got {}",
        large.counters.dependents_examined
    );
    assert!(
        large.counters.edits_written >= 800,
        "expected >= 800 edits, got {}",
        large.counters.edits_written
    );
    assert!(
        large.counters.keeps_written >= 1_000,
        "expected >= 1000 keep votes, got {}",
        large.counters.keeps_written
    );
    assert!(
        large.counters.refusals_written >= 400,
        "expected >= 400 refusals (not_owned + crossing + macro_body + dependent), got {}",
        large.counters.refusals_written
    );

    // 2. Count-based non-quadratic work bounds (100% deterministic, zero flake).
    assert!(
        consulted_scale <= 4.5,
        "consulted entries scaled super-linearly at 4x input: {consulted_scale:.2}x"
    );
    assert!(
        capture_per_ref <= 2.5,
        "capture queries per examined ref too high: {capture_per_ref:.2}"
    );
    assert!(
        large.consulted_len <= large.counters.references_examined as usize,
        "consulted entries ({}) exceeded examined refs ({})",
        large.consulted_len,
        large.counters.references_examined
    );

    // 3. Relative timing budget against the TU's own parse time (no host-load flake).
    assert!(
        plan_vs_parse <= 3.0,
        "plan_requalify ({:.1}ms) exceeded 3.0x parse time ({:.1}ms)",
        large.plan_secs * 1e3,
        large.parse_secs * 1e3
    );

    // 4. Memory growth bounded (< 64 MiB for the entire 400-group TU).
    assert!(
        rss_delta_kb < 64 * 1024,
        "plan_requalify RSS growth {rss_delta_kb} kB exceeded 64 MiB budget"
    );
}

// ---------------------------------------------------------------------------
// WP-195 fix round 2: the reviewer's round-2 findings, each a permanent test
// (operator rule of 2026-11-30: every finding stays a test).

/// A round-2 or round-3 probe by name.
fn probe(name: &str) -> &'static Fr2Probe {
    FR2_PROBES
        .iter()
        .chain(FR3_PROBES)
        .chain(FR4_PROBES)
        .chain(S1_PROBES)
        .find(|p| p.name == name)
        .expect("probe")
}

/// A round-2 or round-3 probe's expected state, refusals and post-image.
fn expect_of(
    name: &str,
) -> &'static (
    &'static str,
    &'static str,
    &'static [&'static str],
    &'static [(&'static str, &'static str)],
) {
    FR2_EXPECT
        .iter()
        .chain(FR3_EXPECT)
        .chain(FR4_EXPECT)
        .chain(S1_EXPECT)
        .find(|e| e.0 == name)
        .expect("expect")
}

/// The rule a probe runs under: `legacy => outer::acme` for an `mt-` probe
/// (a multi-component `to`, fix round 4), `legacy => outer::mid::acme` for
/// an `m3` probe (three components, re-check e), else [`rule`].
fn rule_of(name: &str) -> MigrateRule {
    if name.starts_with("mt-") {
        MigrateRule::parse("legacy", "outer::acme").unwrap()
    } else if name.starts_with("m3") {
        MigrateRule::parse("legacy", "outer::mid::acme").unwrap()
    } else {
        rule()
    }
}

fn fr2_run(name: &str) -> CaseResult {
    let p = probe(name);
    let &(_, state, refusals, post) = expect_of(name);
    let res =
        run_inline_case(name, rule_of(name), p.policy, p.files, post, state, refusals, p.observers)
            .unwrap();
    assert!(res.passed, "{name}: {}", res.summary());
    res
}

/// Compiles every post-image TU with `clang++-19` and, for one with a
/// `main`, runs it (exit 0 is the probe's own check).
fn assert_clang_runs_post(res: &CaseResult) {
    assert_clang_compiles_post(res, "c++20");
    let pairs: Vec<(&str, &[u8])> =
        res.actual_post.iter().map(|(k, v)| (k.as_str(), v.as_slice())).collect();
    let tree = Tree::new(&common::work_root(), &format!("run-{}", res.case), &pairs)
        .expect("create clang run tree");
    let root = tree.root();
    for (tu, text) in &res.actual_post {
        if Path::new(tu).extension().is_none_or(|e| e != "cpp")
            || tu.starts_with("dep/")
            || !text.windows(8).any(|w| w == b"int main")
        {
            continue;
        }
        let exe = root.join(format!("{tu}.bin"));
        let mut cmd = Command::new("clang++-19");
        cmd.arg("-std=c++20").arg("-I").arg(root).arg("-I").arg(root.join("dep"));
        let out = cmd.arg(root.join(tu)).arg("-o").arg(&exe).output().expect("clang++-19");
        assert!(out.status.success(), "{}: {}", res.case, String::from_utf8_lossy(&out.stderr));
        let run = Command::new(&exe).status().expect("run post-image");
        assert!(run.success(), "{}: post-image {tu} computes a different value", res.case);
    }
}

/// A probe whose post-image must compile, run and keep every `spelled`
/// obligation.
fn fr2_correct(name: &str) {
    let res = fr2_run(name);
    assert_clang_runs_post(&res);
    assert_spelled_obligations_hold(&res, "c++20", &rule_of(name));
}

/// A refused probe's pins cure it: with them added to the policy, the plan
/// is accepted (or has nothing to edit), with no refusal, and its
/// post-image compiles and runs.
fn fr2_cured(name: &str, pins: &str) {
    let p = probe(name);
    let policy = format!("{}\n{pins}", p.policy);
    let res = run_inline_case(
        &format!("{name}-cured"),
        rule_of(name),
        &policy,
        p.files,
        &[],
        "verified",
        &[],
        p.observers,
    )
    .unwrap();
    let set = res.edit_set.as_ref().expect("edit set");
    assert!(
        set.state == SetState::Accepted
            || set.refusals.iter().all(|r| r.cause == slip_model::editset::Cause::NoEdit),
        "{name} with {pins}: {}",
        res.summary()
    );
    assert!(res.rendered_refusals.is_empty(), "{name} with {pins}: {}", res.summary());
    assert_clang_runs_post(&res);
    assert_spelled_obligations_hold(&res, "c++20", &rule_of(name));
}

/// WB1 (ruling 7): a crossing keep (`GET(::)`, name token `x` in the body of
/// `#define GET(p) p x`) votes on the body's name token, so the stayer's
/// edit of that token is contested, not accepted with a silent change.
#[test]
fn fr2_wb1_crossing_keep_votes_on_body_name_token() {
    fr2_run("b01-arg-qualifier-body-name");
}

/// WB2 (ruling 6): an untouched alias whose target was found through a
/// directive that no longer applies post-image is not reliable; the uses
/// are respelled (b10 block-scope alias, b11 namespace-scope alias). Kills
/// X3 and X4 (the reliability recursion through aliases and directives).
#[test]
fn fr2_wb2_directive_that_no_longer_applies() {
    fr2_correct("b10-alias-via-abs-directive-other-block");
    fr2_correct("b11-ns-alias-via-abs-directive-other-block");
}

/// WB3 (ruling 1): using-declarations, using-directives and namespace
/// aliases are evaluated. b12: `using sub::y;` in a moving class would
/// reach the dependency's `acme::sub` and is respelled to the namespace it
/// named; b15: a moving `using namespace sub;` that would nominate a
/// namespace merged with a dependency's is refused, its context pinned.
#[test]
fn fr2_wb3_using_declarations_directives_and_aliases() {
    fr2_correct("b12-blockscope-using-decl-moving-class");
    fr2_run("b15-moved-relative-directive-hides-global");
    fr2_cured("b15-moved-relative-directive-hides-global", "stay legacy::f()");
    fr2_correct("b16-alias-in-macro");
}

/// WB4 (ruling 2): a dependent unqualified call with an empty
/// definition-context set is judged from Kiln's per-specialisation ADL set:
/// `call(legacy::K{})` with `K` moving would find a dependency's
/// `acme::helper`; refused with `K` pinned.
#[test]
fn fr2_wb4_dependent_adl_with_empty_found_set() {
    fr2_run("b20-dependent-adl-empty-found-set");
    fr2_cured("b20-dependent-adl-empty-found-set", "stay legacy::K");
    fr2_correct("b43-dependent-base-this-template");
    // No definition-context set, a moving context, and nothing under `to`
    // that ordinary lookup from the moved context could reach: kept.
    fr2_correct("b23-using-dependent-member");
}

/// WB5 (ruling 3): operator and ud-suffix rows are evaluated like calls
/// from Kiln's `how` and associated set (b49 macro form, b50 with a global
/// fallback, b51 without, b52 ud-suffix with a global fallback; b32 friend
/// operators in a CRTP base move with their class and are kept).
#[test]
fn fr2_wb5_operators_and_ud_suffixes() {
    fr2_run("b49-macro-body-dependent-template-id-staying");
    fr2_run("b50-operator-adl-class-stays");
    fr2_cured("b50-operator-adl-class-stays", "stay legacy::operator-");
    fr2_run("b51-operator-adl-only-class-stays");
    fr2_run("b52-udl-staying-global-fallback");
    fr2_cured("b52-udl-staying-global-fallback", "stay legacy::f()");
    fr2_correct("b32-friend-template-in-crtp-base");
}

/// WB6 (ruling 4): R12 before R3/R4: a pasted name that needs an edit is
/// refused `pasted` with its pins (b26 unqualified, b27 qualified), never
/// skipped. Since fix round 3 (SF-C3) b26's capture test, which has no
/// identifier, is judged free and captured: they differ, so it refuses
/// with cause `kiln/unqualified-lookup` and the free reading's pins. With
/// FR2's cure (`stay legacy::f()`) the free reading keeps but the captured
/// one respells (ruling 5's R11 exception), so it is still refused, now
/// `pin none`: whether `helper` is captured is Q4's (WP-3696) to answer.
#[test]
fn fr2_wb6_pasted_names_refused_before_spelling() {
    fr2_run("b26-pasted-name-needs-edit");
    let p = probe("b26-pasted-name-needs-edit");
    let res = run_inline_case(
        "b26-pasted-name-needs-edit-stay-f",
        rule(),
        &format!("{}\nstay legacy::f()", p.policy),
        p.files,
        &[],
        "refused",
        &["refuse(pasted) a.cpp:4:47 pin none"],
        None,
    )
    .unwrap();
    assert!(res.passed, "{}", res.summary());
    fr2_run("b27-pasted-qualified-needs-edit");
}

/// WB7 (ruling 5): a qualified name found through a using-declaration is
/// compared with the using-declaration's scope, and code outside the
/// migrating set is never respelled (b48 overload snapshot, b45/b46
/// libstdc++ `std::malloc`, b53/b54 an owned header read through a
/// read-only one: no pin-none contest).
#[test]
fn fr2_wb7_using_shadow_scope_and_untouched_code() {
    fr2_correct("b48-using-decl-overload-snapshot");
    fr2_correct("b45-std-malloc-cstdlib");
    fr2_correct("b46-std-malloc-string-h-first");
    fr2_run("b53-owned-header-via-ro-header-using-qualified");
    fr2_run("b54-owned-header-via-ro-header-staying-callee");
}

/// SF-B1 (ruling 9): ADL-only calls that involve nothing under `from`, or
/// whose associated namespaces still hold the callee, are kept (b22; in
/// b21 `adl(other::O{})` and `adl(acme::A{})`). b21's third call,
/// `adl(legacy::K{})`, moves `K` into `acme`, where the dependency declares
/// `acme::adl`: ADL post-image also offers it, and only overload resolution
/// could say it is not viable, so it refuses, `K` and its `adl` pinned.
#[test]
fn fr2_sfb1_adl_only_calls_not_over_refused() {
    fr2_run("b21-adl-only-each-root");
    fr2_cured("b21-adl-only-each-root", "stay legacy::K\nstay legacy::adl(legacy::K)");
    fr2_correct("b22-adl-only-untouched-in-moved");
}

/// The fixtures where ADL post-image would offer a dependency's declaration
/// (R6a (ii)/(iii): a greedy template under `to`, or a non-function that
/// turns ADL off) are refused with the movers pinned, never accepted with
/// a changed callee. They are `xfail` in the index (M4-R2 names them
/// `adl_captured`/`adl_only`), so this pins the fail-closed answer.
#[test]
fn fr2_adl_gains_from_dependency_fixtures_refuse() {
    let dir = migrate_fixtures_dir();
    for (case, want) in [
        (
            "planted-swap-template",
            "refuse(unsupported_role) a.cpp:17:10 pin legacy::Base, legacy::Derived, \
             legacy::swap(legacy::Base &, legacy::Base &)",
        ),
        (
            "planted-to-string-template",
            "refuse(unsupported_role) a.cpp:10:10 pin legacy::Item, \
             legacy::to_string(const legacy::Item &)",
        ),
        (
            "planted-hash-value-template",
            "refuse(unsupported_role) a.cpp:10:10 pin legacy::Key, \
             legacy::hash_value(const legacy::Key &)",
        ),
        (
            "adl-greedy-in-home-refused",
            "refuse(unsupported_role) a.cpp:8:10 pin legacy::T, \
             legacy::process(const lib::Vec<legacy::T> &)",
        ),
        (
            "shape-s01-vector-targ-arrival",
            "refuse(unsupported_role) a.cpp:8:10 pin legacy::T, \
             legacy::process(const lib::vector<legacy::T> &)",
        ),
        ("adl-hidden-friend-refused", "refuse(unsupported_role) a.cpp:8:28 pin legacy::sub::g()"),
    ] {
        let res = run_case(&dir.join(case)).unwrap();
        let set = res.edit_set.as_ref().expect("edit set");
        assert_eq!(set.state, SetState::Refused, "{case}: {}", res.summary());
        assert_eq!(
            res.rendered_refusals,
            BTreeSet::from([want.to_owned()]),
            "{case}: {}",
            res.summary()
        );
    }
}

/// SF-B2 (ruling 8): a keep that proves, in its own reading, that the
/// replacement still names its referent accepts it. `val()` in the body of
/// `MK` keeps in the staying expansion `b` and needs `legacy::val` in the
/// moving one `a`; `legacy::val` is valid in both.
#[test]
fn fr2_sfb2_keep_accepts_a_replacement_valid_in_its_reading() {
    let h = "#pragma once\n\
             #define MK(n) constexpr int n() { return val(); }\n\
             namespace legacy { constexpr int val() { return 7; } }\n\
             namespace legacy { MK(a) }\n\
             namespace legacy { MK(b) }\n";
    let a = "#include \"h.h\"\n\
             static_assert(legacy::a() == 7);\n\
             static_assert(legacy::b() == 7);\n";
    let h_post = "#pragma once\n\
                  #define MK(n) constexpr int n() { return legacy::val(); }\n\
                  namespace legacy { constexpr int val() { return 7; } }\n\
                  namespace acme { MK(a) }\n\
                  namespace legacy { MK(b) }\n";
    let a_post = "#include \"h.h\"\n\
                  static_assert(acme::a() == 7);\n\
                  static_assert(legacy::b() == 7);\n";
    let res = run_inline_case(
        "fr2-sfb2-accepting-keep",
        rule(),
        "stay legacy::val()\nstay legacy::b()",
        &[("h.h", h), ("a.cpp", a)],
        &[("h.h", h_post), ("a.cpp", a_post)],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res.passed, "{}", res.summary());
    assert_clang_compiles_post(&res, "c++20");
    assert_spelled_obligations_hold(&res, "c++20", &rule());
}

/// SF-B3 (ruling 10): the votes that the reviewer's surviving mutants
/// removed. b02 (a header read twice under two macro definitions) and b03
/// (three configurations) contest; N12: a conversion-function name found
/// by member lookup casts no vote over its nested type, whose own row
/// is respelled.
#[test]
fn fr2_sfb3_votes_pinned_by_tests() {
    fr2_run("b02-include-twice-macros");
    // Fix round 4: the `using namespace legacy;` of the other configurations
    // would name nothing once `legacy` moves (M4-R4 guard, `dangling_target`).
    fr2_run("b03-three-configs");
    let pre = "namespace legacy { struct T { int v; }; \
               struct C { constexpr operator T() const { return T{4}; } }; }\n\
               constexpr int g() { return legacy::C{}.operator legacy::T().v; }\n\
               static_assert(g() == 4);\n";
    let post = "namespace acme { struct T { int v; }; \
                struct C { constexpr operator T() const { return T{4}; } }; }\n\
                constexpr int g() { return acme::C{}.operator acme::T().v; }\n\
                static_assert(g() == 4);\n";
    let res = run_inline_case(
        "fr2-n12-conversion-member-lookup",
        rule(),
        "",
        &[("a.cpp", pre)],
        &[("a.cpp", post)],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res.passed, "{}", res.summary());
    assert_clang_compiles_post(&res, "c++20");
}

/// Carried items (ruling 12), asserting today's behaviour so a change is
/// seen. N-B1 (b17): the qualified pin set ignores the context, so a
/// header owned in one observer and read-only in another contests with pin
/// none. N-B2 (b40): an alias declared after its use gives a post-image
/// that does not compile (a loud failure, caught by verify); its expected
/// post-image below is today's, not a correct one.
///
/// Fix round 4 (M4-R4 guard): b14 (alias to a moving alias), b24 (a
/// relative directive in a moving block whose target stays) and b42 (a
/// directive through an alias to `::legacy::sub`, which moves away) left
/// their target dangling post-image (`clang++-19`: no namespace named
/// `sub` / `det` / `legacy`). They now refuse `dangling_target`, pinning
/// what keeps the target, or the holder's block, where it is; the pins
/// cure.
#[test]
fn fr2_carried_nb1_nb2_today() {
    fr2_run("b17-alias-header-owned-and-ro");
    fr2_run("b40-alias-declared-after-use");
    for (n, cure) in [
        ("b14-alias-to-moving-alias", "stay legacy::A\nstay legacy::m"),
        ("b24-both-relative-directive-pins", "stay legacy::f()"),
        (
            "b42-directive-to-absolute-alias-moved",
            "stay legacy::sub::y\nstay legacy::A\nstay legacy::f()",
        ),
    ] {
        fr2_run(n);
        assert_cause(n, "dangling_target");
        fr2_cured(n, cure);
    }
}

/// Fix round 2's own LLVM-slice findings (c03, c04, c09, c10): an operator
/// has no capture test (R5 is about identifiers), so a namespace under `to`
/// that a dependency already declares the operator in, reached post-image
/// by ADL through a moving associated class (c03 dependent, c04 not) or by
/// ordinary lookup from a moving context (c09 dependent, c10 not), could
/// offer a better candidate (`clang++-19`: the value changes from 1 to 2).
/// Each is refused with pins that cure it, never kept. c03 was kept before
/// the `AdlReach::Gains` split: K1 turned the gain into "unknown", which a
/// non-moving callee and context then kept.
#[test]
fn fr2_operator_lookup_gains_refused_with_curing_pins() {
    fr2_run("c03-dep-operator-adl-gain");
    fr2_cured("c03-dep-operator-adl-gain", "stay legacy::K");
    fr2_run("c04-nondep-operator-adl-gain");
    fr2_cured("c04-nondep-operator-adl-gain", "stay legacy::K");
    fr2_run("c09-dep-operator-moved-ctx-gain");
    fr2_cured(
        "c09-dep-operator-moved-ctx-gain",
        "stay legacy::operator==(const util::V &, long)\nstay legacy::eq",
    );
    fr2_run("c10-operator-moved-ctx-gain");
    fr2_cured(
        "c10-operator-moved-ctx-gain",
        "stay legacy::operator==(const util::V &, long)\nstay legacy::eq()",
    );
}

/// Ruling 5 for a dependent name with no definition-context found set (a
/// name a dependent base's using-declaration brings in, libstdc++'s
/// `__value` and `__diff_type`): in code that neither moves nor is under
/// `from` it is kept (c05; the LLVM slice refused 17 such sites in
/// `<functional>` and `<ext/numeric_traits.h>` `pin none`). In a moving
/// context it is still refused, the context pinned (c06, carried: class
/// member lookup the move does not change, but Kiln records no found set
/// to show it; see the handback's Kiln requests).
#[test]
fn fr2_dependent_name_without_found_set() {
    fr2_correct("c05-untouched-dependent-base-using");
    fr2_run("c06-moving-dependent-base-using");
    // Fix round 4 (N-D2 guard): `B` stays (S2: its member `value` is
    // declared only) in a block that moves with `D` and `K`; until WP-194's
    // wraps the stay is not honoured, so `B`'s rows refuse
    // `stay_not_honoured`, pinning the block's movers. The pins cure it:
    // with `D` and `K` staying the names are kept, no `pin none`. (The
    // WP-194 world expectation is in `wp194_world_honoured_stays`.)
    assert_cause("c06-moving-dependent-base-using", "stay_not_honoured");
    let p = FR2_PROBES.iter().find(|p| p.name == "c06-moving-dependent-base-using").unwrap();
    let res = run_inline_case(
        "c06-cured",
        rule(),
        "stay legacy::D\nstay legacy::K",
        p.files,
        &[],
        "verified",
        &[],
        p.observers,
    )
    .unwrap();
    assert!(res.rendered_refusals.is_empty(), "c06 with D and K staying: {}", res.summary());
}

/// A declarator-id outside the main file (an out-of-line definition in an
/// included `.inc` or header, LLVM's `Unix/Program.inc`) has no editable
/// range from Kiln (`editable_file_range` gives none even for the name
/// token): refused `crossing` with the curing pins, never skipped (fix
/// round 1 skipped it, ruling 0). The same definition in the main file is
/// edited (c02), and so is a reference in an included `.inc` (c07). In
/// all three `using namespace legacy;` would name nothing once all of
/// `legacy` moves (N-B2, `clang++-19`: no namespace named `legacy`): since
/// fix round 4 (the M4-R4 guard) the directive refuses `dangling_target`,
/// pinning the movers of a block that keeps `legacy` declared.
#[test]
fn fr2_declarator_outside_main_file_refused_crossing() {
    fr2_run("c01-inc-out-of-line-def");
    fr2_run("c08-header-out-of-line-def");
    fr2_cured("c08-header-out-of-line-def", "stay legacy::sys::f()");
    for (n, cure) in [
        ("c02-out-of-line-def-same-file", "stay legacy::sys::f()\nstay legacy::sys::g()"),
        ("c07-inc-reference-not-decl", "stay legacy::sys::f()"),
    ] {
        fr2_run(n);
        assert_cause(n, "dangling_target");
        fr2_cured(n, cure);
    }
    assert_cause("c01-inc-out-of-line-def", "dangling_target");
}

/// The votes the re-check's surviving mutants X2 and X6 removed, where they
/// matter: a macro body expanded both in a moving function, whose `val()`
/// needs `legacy::val()`, and in staying code where the same token keeps:
/// found through a using-directive (c11, R2(c)) or a name a dependent base's
/// using-declaration brings in (c12, no found set, ruling 5). Without the
/// keep's vote the edit lands and the staying expansion calls
/// `legacy::val()` (7, not 1): it must contest.
#[test]
fn fr2_keeps_in_shared_macro_bodies_contest() {
    fr2_run("c11-r2c-keep-in-shared-macro-body");
    fr2_run("c12-no-found-set-keep-in-shared-macro-body");
}

/// Ruling 1 on a using-declaration's snapshot. c14: `using legacy::f;` would
/// become `using acme::f;`, which also snapshots the dependency's
/// `acme::f(double)` (`f(1.0)` would give 2, not 1): refused, `f` pinned.
/// c13: a split (`f(double)` moves, `f(int)` stays) keeps the
/// using-declaration, whose qualifier still names `f(int)`, and the use
/// that found the mover is respelled by its own row (2 as before).
#[test]
fn fr2_using_declaration_merge_refused_split_judged_by_uses() {
    fr2_run("c14-using-decl-merge");
    fr2_cured("c14-using-decl-merge", "stay legacy::f(int)");
    fr2_correct("c13-using-decl-split");
}

/// Ruling 2 with no ADL mover: `helper(t)` in a moving template has an empty
/// definition-context set and ADL only through `other::K`, but from `acme`
/// ordinary lookup would find the dependency's better `acme::helper(T &)`
/// (99, not 1): refused, the context pinned.
#[test]
fn fr2_dependent_empty_set_moved_context_gain() {
    fr2_run("c15-dep-empty-set-moved-ctx-gain");
}

/// Ruling 6 through a chain, and ruling 0's curing pins. c16: a staying
/// `using namespace sub2;` found `sub2` through a directive whose block
/// moves; post-image it would nominate `::sub2` (99, not 6). It is refused
/// pinning that block's mover `legacy::m` (it was `pin none`), which cures
/// it. c17 (kills X3): the alias `S = A1::in` is untouched, but `A1` was
/// found through that moving directive, so `S` is not reliable and `S::y`
/// is respelled from the root.
#[test]
fn fr2_directive_and_alias_chains() {
    fr2_run("c16-directive-chain");
    fr2_cured("c16-directive-chain", "stay legacy::m");
    fr2_correct("c17-alias-chain");
}

/// Ruling 5. c18: untouched code naming `other2::f`, found through
/// `other2`'s using-directives (resolved and dependent), is neither
/// respelled nor refused; c19 is the same beside a dependency's
/// `acme::other2`. c20: a qualifier under `from` (`legacy::sub2::f()`,
/// found through `sub2`'s directive to `::other`) is respelled by its
/// referent.
#[test]
fn fr2_qualified_names_found_through_directives() {
    fr2_correct("c18-untouched-qualified-through-directive");
    fr2_correct("c19-untouched-qualified-captured-identifier");
    fr2_correct("c20-moved-qualifier-through-directive");
}

/// A name found through a namespace-scope using-declaration beside a
/// template overload (`std::isalpha` with `<locale>`'s templates). Since
/// Kiln WP-3719 (pin `fba458ceb`) the shadow is recorded, so R2(a) compares
/// the qualifier with the using-declaration's scope (MF-C1, fix round 3):
/// c22 keeps `wrap::isal(2)` in moved code; c24 respells the moving
/// qualifier `acme::wrap::isal(1)`; c23's dependent form is kept. Each
/// post-image compiles and runs. Where Kiln records no shadow, see
/// `fr3_missing_shadow_refuses`.
#[test]
fn fr2_names_found_through_a_shadow_beside_an_overload() {
    fr2_correct("c22-shadow-beside-template-overload");
    fr2_correct("c24-shadow-scope-under-from-entity-stays");
    fr2_correct("c23-dependent-qualified-through-shadow");
}

/// WB7 in the dependent loop (c25, kills R5g): `wrap::g(t)` in a moving
/// template finds both `other::g` overloads through `wrap`'s
/// using-declaration (Kiln records the shadows: nothing else overloads
/// them); the qualifier is compared with `wrap`, which stays, so it is kept
/// (it was refused `pin none`).
#[test]
fn fr2_dependent_qualified_name_found_through_a_shadow() {
    fr2_correct("c25-dependent-qualified-through-shadow-alone");
}

/// The claims inside `lo..hi`: the `Replace` texts and the `Refuse` reasons.
fn r5_claims_in(
    edits: &slip_model::edits::Edits,
    lo: u64,
    hi: u64,
) -> (Vec<String>, Vec<slip_model::edits::Reason>) {
    let inside: Vec<_> =
        edits.claims.iter().filter(|c| c.lo >= lo && c.hi <= hi).cloned().collect();
    let reps = replaced_spelled_texts(&slip_model::edits::Edits {
        claims: inside.clone(),
        ..edits.clone()
    });
    let refused = inside
        .iter()
        .filter(|c| c.stance == slip_model::edits::Stance::Refuse)
        .map(|c| c.reason)
        .collect();
    (reps, refused)
}

fn r5_run(tag: &str, files: &[(&str, &str)], captured: &[u8]) -> slip_model::edits::Edits {
    let mut status = HashMap::new();
    status.insert(captured.to_vec(), CaptureStatus::Captured);
    run_engine_on_tu(
        tag,
        rule(),
        "",
        files,
        "a.cpp",
        MapCapture { status, ..Default::default() },
        DirectiveDecision::Untouched,
        None,
    )
    .0
}

/// Ruling 5 with capture (c19; kills R5e, R5f): capture is per file, so a
/// moving context in `a.cpp` (beside a dependency's `acme::other2`) makes
/// `other2` captured for the untouched code too. Its resolved names are
/// respelled by their referents (R3: `other::f`, `other3::f`, the entities
/// the directives found) and its dependent name is
/// refused `dependent` (`09` §11.3: no pin cures capture); none is kept with
/// the bare spelling.
#[test]
fn fr2_untouched_code_with_a_captured_first_identifier() {
    let p = FR2_PROBES
        .iter()
        .find(|p| p.name == "c19-untouched-qualified-captured-identifier")
        .unwrap();
    let a = p.files.iter().find(|f| f.0 == "a.cpp").unwrap().1;
    let edits = r5_run("fr2-r5-captured-untouched", p.files, b"other2");
    let lo = u64::try_from(a.find("namespace stays").unwrap()).unwrap();
    let hi = u64::try_from(a.find("static_assert(stays").unwrap()).unwrap();
    let (reps, refused) = r5_claims_in(&edits, lo, hi);
    assert_eq!(reps, ["other::f", "other3::f"], "resolved names respelled by referent (R3)");
    assert_eq!(refused, [slip_model::edits::Reason::Dependent], "the dependent name refused");
}

/// R11 through a qualifier (c21; kills R5e, R5f): code in a resident `acme`
/// names `other2::f`; `legacy::other2` arrives as `acme::other2`, so the
/// unchanged chain finds the arrival post-image (a silent `1 -> 2`). Nothing
/// it names is under `from` and its context does not move, yet the captured
/// first identifier is respelled (`::other2::f`) or, dependent, refused.
#[test]
fn fr2_arrival_captures_an_untouched_qualified_name() {
    let a = "namespace other2 {\n\
             constexpr int f() { return 1; }\n\
             template <class T> constexpr int g(T) { return 1; }\n\
             }\n\
             namespace legacy { namespace other2 {\n\
             constexpr int f() { return 2; }\n\
             template <class T> constexpr int g(T) { return 2; }\n\
             } }\n\
             namespace acme {\n\
             constexpr int h() { return other2::f(); }\n\
             template <class T> constexpr int d(T t) { return other2::g(t); }\n\
             }\n\
             static_assert(acme::h() == 1);\n\
             static_assert(acme::d(0) == 1);\n";
    let edits = r5_run("fr2-r11-arrival-qualified", &[("a.cpp", a)], b"other2");
    let lo = u64::try_from(a.find("namespace acme").unwrap()).unwrap();
    let hi = u64::try_from(a.find("static_assert(acme").unwrap()).unwrap();
    let (reps, refused) = r5_claims_in(&edits, lo, hi);
    assert_eq!(reps, ["::other2::f"], "the arrival's capture is respelled away");
    assert_eq!(refused, [slip_model::edits::Reason::Dependent], "the dependent name refused");
}

/// The remaining round-2 probes, which were already right: they stay right.
#[test]
fn fr2_other_probes_stay_right() {
    fr2_run("b13-blockscope-fn-redecl");
    for n in [
        "b25-member-template-args",
        "b30-friend-in-class-template",
        "b31-friend-in-class",
        "b47-dependent-template-id-staying",
    ] {
        fr2_correct(n);
    }
    // Fix round 4 (the M4-R4 guard, as worded): the alias `S = sub` in the
    // staying `f()` named `legacy::v1::sub`, which moves away; nothing that
    // stays keeps it declared, so it is refused `dangling_target` even
    // though the spelling would reach the global `::sub` and `S` is no
    // longer used once `S::y` is respelled (an over-refusal the guard
    // accepts until M4-R4 retargets; the old image is in
    // `wp194_world_honoured_stays`). Staying `legacy::sub::y` cures it.
    fr2_run("b41-inline-ns-relative-alias-staying");
    assert_cause("b41-inline-ns-relative-alias-staying", "dangling_target");
    fr2_cured("b41-inline-ns-relative-alias-staying", "stay legacy::sub::y");
}

/// Ruling 0: no row reaches a default. Every row of every round-2 probe is
/// kept, replaced, refused, or is a namespace component of a decided row
/// (`m4.r1a.defaults_reached`, read here through the debug counter).
#[test]
fn fr2_ruling0_no_row_reaches_a_default() {
    for p in FR2_PROBES {
        let &(_, state, refusals, post) = FR2_EXPECT.iter().find(|e| e.0 == p.name).unwrap();
        let _ =
            run_inline_case(p.name, rule(), p.policy, p.files, post, state, refusals, p.observers)
                .unwrap();
    }
    assert_eq!(slip_refactor::requalify::defaults_reached_total(), 0, "a row reached a default");
}

/// The reviewer's round-2 probes (`docs/wp/WP-195.md` fix round 2), landed
/// as permanent tests. Rule `legacy => acme` throughout.
struct Fr2Probe {
    name: &'static str,
    policy: &'static str,
    files: &'static [(&'static str, &'static str)],
    observers: Option<&'static [(&'static str, &'static [&'static str])]>,
}

const FR2_PROBES: &[Fr2Probe] = &[
    Fr2Probe {
        name: "c25-dependent-qualified-through-shadow-alone",
        policy: "",
        files: &[(
            "a.cpp",
            r"namespace other { constexpr int g(int) { return 1; } constexpr int g(double) { return 2; } }
namespace wrap { using ::other::g; }
namespace legacy { template <class T> constexpr int m(T t) { return wrap::g(t); } }
static_assert(legacy::m(0) == 1);
",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "c24-shadow-scope-under-from-entity-stays",
        policy: "",
        files: &[(
            "a.cpp",
            r"constexpr int isal(int c) { return c + 1; }
namespace legacy { namespace wrap { using ::isal; template <class C> constexpr int isal(C, long) { return 0; } } }
namespace stays { constexpr int h() { return legacy::wrap::isal(1); } }
static_assert(stays::h() == 2);
",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "c22-shadow-beside-template-overload",
        policy: "",
        files: &[(
            "a.cpp",
            r"constexpr int isal(int c) { return c + 1; }
namespace wrap { using ::isal; template <class C> constexpr int isal(C, long) { return 0; } }
namespace legacy { constexpr int m() { return wrap::isal(2); } }
namespace stays { constexpr int h() { return wrap::isal(1); } }
static_assert(stays::h() == 2);
static_assert(legacy::m() == 3);
",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "c23-dependent-qualified-through-shadow",
        policy: "",
        files: &[(
            "a.cpp",
            r"namespace other { constexpr int g(int) { return 1; } }
namespace wrap { using ::other::g; template <class T> constexpr int g(T, long) { return 0; } }
namespace legacy { template <class T> constexpr int m(T t) { return wrap::g(t); } }
namespace stays { template <class T> constexpr int h(T t) { return wrap::g(t); } }
static_assert(legacy::m(0) == 1);
static_assert(stays::h(0) == 1);
",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "c19-untouched-qualified-captured-identifier",
        policy: "",
        files: &[
            (
                "dep/d.h",
                r"#pragma once
namespace acme { constexpr int other2 = 0; }
",
            ),
            (
                "a.cpp",
                r#"#include "dep/d.h"
namespace other { constexpr int f(int) { return 1; } }
namespace other3 { constexpr int f(double) { return 2; } }
namespace other2 { using namespace other; using namespace other3; }
namespace legacy { constexpr int m() { return 3 + acme::other2; } }
namespace stays {
constexpr int h() { return other2::f(1) + other2::f(1.0); }
template <class T> constexpr int d(T t) { return other2::f(t); }
}
static_assert(stays::h() == 3);
static_assert(stays::d(0) == 1);
static_assert(legacy::m() == 3);
"#,
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "c18-untouched-qualified-through-directive",
        policy: "",
        files: &[(
            "a.cpp",
            r"namespace other { constexpr int f(int) { return 1; } }
namespace other3 { constexpr int f(double) { return 2; } }
namespace other2 { using namespace other; using namespace other3; }
namespace legacy { constexpr int m() { return 3; } }
namespace stays {
constexpr int h() { return other2::f(1) + other2::f(1.0); }
template <class T> constexpr int d(T t) { return other2::f(t); }
}
static_assert(stays::h() == 3);
static_assert(stays::d(0) == 1);
static_assert(legacy::m() == 3);
",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "c20-moved-qualifier-through-directive",
        policy: "",
        files: &[(
            "a.cpp",
            r"namespace other { constexpr int f() { return 1; } }
namespace legacy { namespace sub2 { using namespace ::other; } constexpr int k() { return 0; } }
constexpr int h() { return legacy::sub2::f(); }
static_assert(h() == 1);
static_assert(legacy::k() == 0);
",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "c11-r2c-keep-in-shared-macro-body",
        policy: "stay legacy::val()",
        files: &[(
            "a.cpp",
            r"#define CALLV() val()
namespace util { constexpr int val() { return 1; } }
namespace legacy { constexpr int val() { return 7; } }
namespace stays { using namespace util; constexpr int b() { return CALLV(); } }
namespace legacy { constexpr int a() { return CALLV(); } }
static_assert(stays::b() == 1);
static_assert(legacy::a() == 7);
",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "c12-no-found-set-keep-in-shared-macro-body",
        policy: "stay legacy::val()",
        files: &[(
            "a.cpp",
            r"#define CALLV() val()
namespace legacy { constexpr int val() { return 7; } }
namespace stays {
struct B { static constexpr int val() { return 1; } };
template <class T> struct D : T { using T::val; static constexpr int g() { return CALLV(); } };
}
namespace legacy { constexpr int a() { return CALLV(); } }
static_assert(stays::D<stays::B>::g() == 1);
static_assert(legacy::a() == 7);
",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "c13-using-decl-split",
        policy: "stay legacy::f(int)",
        files: &[(
            "a.cpp",
            r"namespace legacy { constexpr int f(int) { return 1; } }
namespace legacy { constexpr int f(double) { return 2; } }
namespace stays { using legacy::f; constexpr int g() { return f(1.0); } }
static_assert(stays::g() == 2);
",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "c14-using-decl-merge",
        policy: "",
        files: &[
            (
                "dep/d.h",
                r"#pragma once
namespace acme { constexpr int f(double) { return 2; } }
",
            ),
            (
                "a.cpp",
                r#"#include "dep/d.h"
namespace legacy { constexpr int f(int) { return 1; } }
namespace stays { using legacy::f; constexpr int g() { return f(1.0); } }
static_assert(stays::g() == 1);
"#,
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "c15-dep-empty-set-moved-ctx-gain",
        policy: "",
        files: &[
            (
                "dep/a.h",
                r"#pragma once
namespace acme { template <class T> constexpr int helper(T &) { return 99; } }
",
            ),
            (
                "a.cpp",
                r#"#include "dep/a.h"
namespace other { struct K { int v = 1; }; constexpr int helper(const K &k) { return k.v; } }
namespace legacy { template <class T> constexpr int call(T t) { return helper(t); } }
static_assert(legacy::call(other::K{}) == 1);
"#,
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "c16-directive-chain",
        policy: "stay legacy::k\nstay legacy::f()\nstay legacy::det::sub2::in::y",
        files: &[(
            "a.cpp",
            r"namespace sub2 { namespace in { constexpr int y = 99; } }
namespace legacy { namespace det { namespace sub2 { namespace in { constexpr int y = 6; } } } }
namespace legacy { using namespace ::legacy::det; constexpr int m = 1; }
namespace legacy { using namespace sub2; constexpr int k = 0; }
namespace legacy { constexpr int f() { namespace S = in; return S::y; } }
static_assert(legacy::f() == 6);
",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "c17-alias-chain",
        policy: "stay legacy::A1\nstay legacy::k\nstay legacy::f()\nstay legacy::det::sub2::in::y",
        files: &[(
            "a.cpp",
            r"namespace sub2 { namespace in { constexpr int y = 99; } }
namespace legacy { namespace det { namespace sub2 { namespace in { constexpr int y = 6; } } } }
namespace legacy { using namespace ::legacy::det; constexpr int m = 1; }
namespace legacy { namespace A1 = sub2; constexpr int k = 0; }
namespace legacy { constexpr int f() { namespace S = A1::in; return S::y; } }
static_assert(legacy::f() == 6);
",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "c09-dep-operator-moved-ctx-gain",
        policy: "",
        files: &[
            (
                "dep/acme.h",
                "#pragma once\nnamespace acme { template <class A> constexpr int operator==(const A &, int) { return 2; } }\n",
            ),
            (
                "a.cpp",
                "#include \"acme.h\"\n\
namespace util { struct V {}; }\n\
namespace legacy {\n\
constexpr int operator==(const util::V &, long) { return 1; }\n\
template <class T> constexpr int eq(const T &t) { return t == 0; }\n\
}\n\
static_assert(legacy::eq(util::V{}) == 1);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "c10-operator-moved-ctx-gain",
        policy: "",
        files: &[
            (
                "dep/acme.h",
                "#pragma once\nnamespace acme { template <class A> constexpr int operator==(const A &, int) { return 2; } }\n",
            ),
            (
                "a.cpp",
                "#include \"acme.h\"\n\
namespace util { struct V {}; }\n\
namespace legacy {\n\
constexpr int operator==(const util::V &, long) { return 1; }\n\
constexpr int eq() { return util::V{} == 0; }\n\
}\n\
static_assert(legacy::eq() == 1);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "c01-inc-out-of-line-def",
        policy: "",
        files: &[
            ("h.h", "#pragma once\nnamespace legacy { namespace sys { int f(); int g(); } }\n"),
            ("x.inc", "int sys::f() { return 1; }\nint legacy::sys::g() { return 2; }\n"),
            ("a.cpp", "#include \"h.h\"\nusing namespace legacy;\n#include \"x.inc\"\n"),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "c02-out-of-line-def-same-file",
        policy: "",
        files: &[
            ("h.h", "#pragma once\nnamespace legacy { namespace sys { int f(); int g(); } }\n"),
            (
                "a.cpp",
                "#include \"h.h\"\nusing namespace legacy;\nint sys::f() { return 1; }\nint legacy::sys::g() { return 2; }\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "c03-dep-operator-adl-gain",
        policy: "",
        files: &[
            (
                "dep/acme.h",
                "#pragma once\nnamespace acme { template <class A> constexpr int operator==(const A &, int) { return 2; } }\n",
            ),
            (
                "a.cpp",
                "#include \"acme.h\"\n\
namespace util { template <class T> struct W {}; template <class T> constexpr int operator==(const W<T> &, long) { return 1; } }\n\
namespace legacy { struct K {}; }\n\
namespace user { template <class T> constexpr int eq(const T &t) { return t == 0; } }\n\
static_assert(user::eq(util::W<legacy::K>{}) == 1);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "c04-nondep-operator-adl-gain",
        policy: "",
        files: &[
            (
                "dep/acme.h",
                "#pragma once\nnamespace acme { template <class A> constexpr int operator==(const A &, int) { return 2; } }\n",
            ),
            (
                "a.cpp",
                "#include \"acme.h\"\n\
namespace util { template <class T> struct W {}; template <class T> constexpr int operator==(const W<T> &, long) { return 1; } }\n\
namespace legacy { struct K {}; }\n\
namespace user { constexpr int eq() { return util::W<legacy::K>{} == 0; } }\n\
static_assert(user::eq() == 1);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "c05-untouched-dependent-base-using",
        policy: "",
        files: &[
            (
                "dep/u.h",
                "#pragma once\n\
namespace util {\n\
template <class T> struct B { static const bool value = true; using diff = long; };\n\
template <class T> struct D : B<T> {\n\
  using B<T>::value;\n\
  using typename B<T>::diff;\n\
  enum { w = value ? 1 : 0 };\n\
  constexpr bool pre(diff len) const { diff s = len; return s > 0; }\n\
};\n\
}\n",
            ),
            (
                "a.cpp",
                "#include \"u.h\"\nnamespace legacy { struct K {}; }\n\
static_assert(util::D<legacy::K>{}.pre(3));\n\
static_assert(util::D<legacy::K>::w == 1);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "c06-moving-dependent-base-using",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace legacy {\n\
template <class T> struct B { static const bool value = true; using diff = long; };\n\
template <class T> struct D : B<T> {\n\
  using B<T>::value;\n\
  using typename B<T>::diff;\n\
  enum { w = value ? 1 : 0 };\n\
  constexpr bool pre(diff len) const { diff s = len; return s > 0; }\n\
};\n\
struct K {};\n\
}\n\
static_assert(legacy::D<legacy::K>{}.pre(3));\n\
static_assert(legacy::D<legacy::K>::w == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "c07-inc-reference-not-decl",
        policy: "",
        files: &[
            (
                "h.h",
                "#pragma once\nnamespace legacy { namespace sys { constexpr int f() { return 1; } } }\n",
            ),
            ("x.inc", "constexpr int h() { return sys::f(); }\n"),
            (
                "a.cpp",
                "#include \"h.h\"\nusing namespace legacy;\n#include \"x.inc\"\nstatic_assert(h() == 1);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "c08-header-out-of-line-def",
        policy: "",
        files: &[
            ("h.h", "#pragma once\nnamespace legacy { namespace sys { int f(); } }\n"),
            ("x.h", "int legacy::sys::f() { return 1; }\n"),
            ("a.cpp", "#include \"h.h\"\n#include \"x.h\"\n"),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "b01-arg-qualifier-body-name",
        policy: "stay legacy::s()",
        files: &[(
            "a.cpp",
            "#define GET(p) p x\n\
             constexpr int x = 3;\n\
             namespace legacy { constexpr int x = 1; }\n\
             namespace legacy { constexpr int s() { return GET(); } }\n\
             constexpr int g() { return GET(::); }\n\
             static_assert(legacy::s() == 1);\n\
             static_assert(g() == 3);\n",
        )],
        observers: None,
    },
    // B02 (Q2): the same file included twice with different macros.
    Fr2Probe {
        name: "b02-include-twice-macros",
        policy: "stay legacy::f1()",
        files: &[
            ("v.inc", "constexpr int FN() { return val; }\n"),
            (
                "a.cpp",
                "constexpr int val = 5;\n\
                 namespace legacy { constexpr int val = 1; }\n\
                 namespace legacy {\n\
                 #define FN f1\n\
                 #include \"v.inc\"\n\
                 #undef FN\n\
                 }\n\
                 #define FN f2\n\
                 #include \"v.inc\"\n\
                 #undef FN\n\
                 static_assert(legacy::f1() == 1);\n\
                 static_assert(f2() == 5);\n",
            ),
        ],
        observers: None,
    },
    // B03 (Q2): three configurations of one header: A keeps (global), B and C
    // replace identically.
    Fr2Probe {
        name: "b03-three-configs",
        policy: "",
        files: &[
            (
                "h.h",
                "#pragma once\n\
                 namespace legacy { constexpr int val() { return 1; } }\n\
                 #ifdef CFG_A\n\
                 constexpr int val() { return 2; }\n\
                 #else\n\
                 using namespace legacy;\n\
                 #endif\n\
                 constexpr int get() { return val(); }\n",
            ),
            ("a.cpp", "#define CFG_A 1\n#include \"h.h\"\nstatic_assert(get() == 2);\n"),
            ("b.cpp", "#include \"h.h\"\nstatic_assert(get() == 1);\n"),
            ("c.cpp", "#include \"h.h\"\nstatic_assert(get() == 1);\n"),
        ],
        observers: Some(&[("a.cpp", &[]), ("b.cpp", &[]), ("c.cpp", &[])]),
    },
    // B10 (Q3): alias in a staying function whose first component is found
    // through an absolute using-directive in a moving block of the same
    // namespace. The directive is "reliable" but no longer applies post-image.
    Fr2Probe {
        name: "b10-alias-via-abs-directive-other-block",
        policy: "stay legacy::det::sub2::y\nstay legacy::f()",
        files: &[(
            "a.cpp",
            "namespace sub2 { constexpr int y = 99; }\n\
             namespace legacy { namespace det { namespace sub2 { constexpr int y = 6; } } }\n\
             namespace legacy { using namespace ::legacy::det; constexpr int m = 1; }\n\
             namespace legacy { constexpr int f() { namespace S = sub2; return S::y; } }\n\
             static_assert(legacy::f() == 6);\n",
        )],
        observers: None,
    },
    // B11 (Q3): same, but the alias is at namespace scope in a staying block
    // (alias pinned by its function's block).
    Fr2Probe {
        name: "b11-ns-alias-via-abs-directive-other-block",
        policy: "stay legacy::det::sub2::y\nstay legacy::f()\nstay legacy::S",
        files: &[(
            "a.cpp",
            "namespace sub2 { constexpr int y = 99; }\n\
             namespace legacy { namespace det { namespace sub2 { constexpr int y = 6; } } }\n\
             namespace legacy { using namespace ::legacy::det; constexpr int m = 1; }\n\
             namespace legacy { namespace S = sub2; constexpr int f() { return S::y; } }\n\
             static_assert(legacy::f() == 6);\n",
        )],
        observers: None,
    },
    // B12 (Q3): a block-scope using-declaration inside a function of a moving
    // class, written relative; the use is found in a local scope (R2(0)).
    Fr2Probe {
        name: "b12-blockscope-using-decl-moving-class",
        policy: "stay legacy::sub::y",
        files: &[
            (
                "dep/a.h",
                "#pragma once\nnamespace acme { namespace sub { constexpr int y = 99; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/a.h\"\n\
                 namespace legacy { namespace sub { constexpr int y = 6; } }\n\
                 namespace legacy { struct C { static constexpr int m() { using sub::y; return y; } }; }\n\
                 static_assert(legacy::C::m() == 6);\n",
            ),
        ],
        observers: None,
    },
    // B13 (R2(0) class): a block-scope function redeclaration inside a moving
    // function names the innermost enclosing namespace's function.
    Fr2Probe {
        name: "b13-blockscope-fn-redecl",
        policy: "stay legacy::helper()",
        files: &[
            ("dep/a.h", "#pragma once\nnamespace acme { inline int helper() { return 99; } }\n"),
            (
                "a.cpp",
                "#include \"dep/a.h\"\n\
                 namespace legacy { inline int helper() { return 6; } }\n\
                 namespace legacy { inline int f() { int helper(); return helper(); } }\n\
                 int main() { return legacy::f() == 6 ? 0 : 1; }\n",
            ),
        ],
        observers: None,
    },
    // B14 (Q3): relative alias in a staying block whose target namespace's
    // first component is found through an alias chain (alias -> alias) with
    // the inner alias in a moving block.
    Fr2Probe {
        name: "b14-alias-to-moving-alias",
        policy: "stay legacy::sub::y\nstay legacy::f()",
        files: &[(
            "a.cpp",
            "namespace A { constexpr int y = 99; }\n\
             namespace legacy { namespace sub { constexpr int y = 6; } }\n\
             namespace legacy { namespace A = sub; constexpr int m = 1; }\n\
             namespace legacy { constexpr int f() { namespace B = A; return B::y; } }\n\
             static_assert(legacy::f() == 6);\n",
        )],
        observers: None,
    },
    // B15 (Q3): a moving using-directive at namespace scope makes a relative
    // directive's target change for OTHER kept names (R2(b) of `w`).
    Fr2Probe {
        name: "b15-moved-relative-directive-hides-global",
        policy: "stay legacy::sub::y",
        files: &[
            (
                "dep/a.h",
                "#pragma once\nnamespace acme { namespace sub { constexpr int w = 99; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/a.h\"\n\
                 constexpr int w = 5;\n\
                 namespace legacy { namespace sub { constexpr int y = 6; } }\n\
                 namespace legacy { constexpr int f() { using namespace sub; return w + y; } }\n\
                 static_assert(legacy::f() == 11);\n",
            ),
        ],
        observers: None,
    },
    // B16 (Q3): target in macros: an alias written in an owned macro body
    // used in a moving block.
    Fr2Probe {
        name: "b16-alias-in-macro",
        policy: "stay legacy::sub::y",
        files: &[
            (
                "dep/a.h",
                "#pragma once\nnamespace acme { namespace sub { constexpr int y = 99; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/a.h\"\n\
                 #define MKALIAS namespace S = sub;\n\
                 namespace legacy { namespace sub { constexpr int y = 6; } }\n\
                 namespace legacy { MKALIAS constexpr int f() { return S::y; } }\n\
                 static_assert(legacy::f() == 6);\n",
            ),
        ],
        observers: None,
    },
    // B17 (Q3): header owned in one observer and read-only (per inclusion) in
    // another: a relative alias in the header inside a moving block.
    Fr2Probe {
        name: "b17-alias-header-owned-and-ro",
        policy: "stay legacy::sub::y",
        files: &[
            (
                "dep/a.h",
                "#pragma once\nnamespace acme { namespace sub { constexpr int y = 99; } }\n",
            ),
            ("al.h", "namespace S = sub;\nconstexpr int fy() { return S::y; }\n"),
            (
                "dep/r.h",
                "#pragma once\nnamespace rdep { namespace sub { constexpr int y = 3; }\n#include \"al.h\"\n}\n",
            ),
            (
                "a.cpp",
                "#include \"dep/a.h\"\n\
                 #include \"dep/r.h\"\n\
                 namespace legacy { namespace sub { constexpr int y = 6; } }\n\
                 namespace legacy {\n\
                 #include \"al.h\"\n\
                 }\n\
                 static_assert(legacy::fy() == 6 && rdep::fy() == 3);\n",
            ),
        ],
        observers: None,
    },
    // B20 (Q4): dependent unqualified call whose definition-context found set
    // is empty (callee declared after the template); the argument type moves
    // and a dependency declares a candidate in the new root.
    Fr2Probe {
        name: "b20-dependent-adl-empty-found-set",
        policy: "stay legacy::call\nstay legacy::helper(legacy::K)",
        files: &[
            (
                "dep/a.h",
                "#pragma once\nnamespace acme { template <class T> constexpr int helper(T) { return 99; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/a.h\"\n\
                 namespace legacy { struct K { int v = 1; }; }\n\
                 namespace legacy {\n\
                 template <class T> constexpr int call(T t) { return helper(t); }\n\
                 constexpr int helper(K k) { return k.v; }\n\
                 }\n\
                 static_assert(legacy::call(legacy::K{}) == 1);\n",
            ),
        ],
        observers: None,
    },
    // B21 (Q4): ADL-only non-dependent calls with an argument from each root,
    // and one from a namespace the rule does not touch, in a staying context.
    Fr2Probe {
        name: "b21-adl-only-each-root",
        policy: "",
        files: &[
            (
                "dep/a.h",
                "#pragma once\nnamespace acme { struct A {}; constexpr int adl(A) { return 3; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/a.h\"\n\
                 namespace other { struct O {}; constexpr int adl(O) { return 2; } }\n\
                 namespace legacy { struct K {}; constexpr int adl(K) { return 1; } }\n\
                 constexpr int f() { return adl(other::O{}) * 10 + adl(acme::A{}) * 100; }\n\
                 constexpr int g() { return adl(legacy::K{}); }\n\
                 static_assert(f() == 320 && g() == 1);\n",
            ),
        ],
        observers: None,
    },
    // B22 (Q4): ADL-only call to a stayer `std`-like namespace from inside a
    // moving function (nothing it names moves).
    Fr2Probe {
        name: "b22-adl-only-untouched-in-moved",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace other { struct O {}; constexpr int adl(O) { return 2; } }\n\
             namespace legacy { constexpr int f() { return adl(other::O{}); } }\n\
             static_assert(legacy::f() == 2);\n",
        )],
        observers: None,
    },
    // B23 (Q4): `using B<T>::g` of a dependent member, then an unqualified call.
    Fr2Probe {
        name: "b23-using-dependent-member",
        policy: "stay legacy::g()",
        files: &[(
            "a.cpp",
            "namespace legacy { constexpr int g() { return 1; } }\n\
             namespace legacy {\n\
             template <class T> struct B { constexpr int g() const { return 5; } };\n\
             template <class T> struct D : B<T> { using B<T>::g; constexpr int h() const { return g() + legacy::g(); } };\n\
             }\n\
             static_assert(legacy::D<int>{}.h() == 6);\n",
        )],
        observers: None,
    },
    // B24 (Q2): pins must cure — Both-lookup found through a relative
    // directive in the moving block; pin is ctx(p) only.
    Fr2Probe {
        name: "b24-both-relative-directive-pins",
        policy: "stay legacy::det::s(other::K)",
        files: &[(
            "a.cpp",
            "namespace other { struct K {}; }\n\
             namespace legacy { namespace det { constexpr int s(other::K) { return 1; } } }\n\
             namespace legacy { using namespace det; constexpr int f() { return s(other::K{}); } }\n\
             static_assert(legacy::f() == 1);\n",
        )],
        observers: None,
    },
    // B25 (Q2 over-refusal): member template-ids whose arguments name a
    // mover; the universal R2(d)/R2(0) keep vote must not cover the args.
    Fr2Probe {
        name: "b25-member-template-args",
        policy: "stay legacy::H\nstay legacy::g()",
        files: &[(
            "a.cpp",
            "namespace legacy { struct Mine { static constexpr int v = 3; }; }\n\
             namespace legacy { struct H { template <class T> constexpr int get() const { return T::v; } template <class T> static constexpr int sget() { return T::v; } }; }\n\
             namespace legacy { constexpr int g() { return H{}.get<Mine>() + H::sget<Mine>() + H{}.template get<Mine>(); } }\n\
             static_assert(legacy::g() == 9);\n",
        )],
        observers: None,
    },
    // B26 (Q4 silent paths): a pasted name that needs an edit (R4 and R3):
    // `written_unqual_bytes` runs before R12's classification.
    Fr2Probe {
        name: "b26-pasted-name-needs-edit",
        policy: "stay legacy::helper()",
        files: &[(
            "a.cpp",
            "#define CAT(a, b) a##b\n\
             namespace legacy { constexpr int helper() { return 1; } }\n\
             constexpr int helper() { return 2; }\n\
             namespace legacy { constexpr int f() { return CAT(hel, per)(); } }\n\
             static_assert(legacy::f() == 1);\n",
        )],
        observers: None,
    },
    // The LLVM ALL-TU fold failed with `unit_unknown: owned moving unit
    // llvm::details::operator-` (TypeSize.h: a friend defined inside a
    // class template). Minimal form.
    Fr2Probe {
        name: "b30-friend-in-class-template",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace legacy { namespace details {\n\
             template <class T> struct Q { int v; friend constexpr Q operator-(Q a, Q b) { return {a.v - b.v}; } };\n\
             } }\n\
             constexpr int k() { return (legacy::details::Q<int>{3} - legacy::details::Q<int>{1}).v; }\n\
             static_assert(k() == 2);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "b31-friend-in-class",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace legacy { namespace details {\n\
             struct Q { int v; friend constexpr Q operator-(Q a, Q b) { return {a.v - b.v}; } };\n\
             } }\n\
             constexpr int k() { return (legacy::details::Q{3} - legacy::details::Q{1}).v; }\n\
             static_assert(k() == 2);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "b32-friend-template-in-crtp-base",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace legacy { namespace details {\n\
             template <class L, class V> class B { protected: V q; public: constexpr B(V x) : q(x) {}\n\
             friend constexpr L operator-(const L &a, const L &b) { return L(a.q - b.q); }\n\
             template <class U = V> friend constexpr L operator-(const L &a) { return L(-a.q); }\n\
             constexpr V get() const { return q; } };\n\
             }\n\
             struct E : details::B<E, int> { constexpr E(int x) : B(x) {} };\n\
             }\n\
             constexpr int k() { return (-(legacy::E(3) - legacy::E(1))).get(); }\n\
             static_assert(k() == -2);\n",
        )],
        observers: None,
    },
    // LLVM slice: `std::malloc` / `std::memcpy` / `std::max_align_t` in
    // moving `llvm` code got `Replace "::malloc"` in some TUs and `Keep` in
    // others (contested). Same with real libstdc++ headers here.
    Fr2Probe {
        name: "b45-std-malloc-cstdlib",
        policy: "",
        files: &[(
            "a.cpp",
            "#include <cstdlib>\n\
             #include <cstring>\n\
             #include <cstddef>\n\
             namespace legacy { inline void *f(unsigned long n) { void *p = std::malloc(n); std::memcpy(p, p, 0); return p; } }\n\
             namespace legacy { constexpr unsigned long a = alignof(std::max_align_t); }\n\
             int main() { std::free(legacy::f(4)); return legacy::a == 0; }\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "b46-std-malloc-string-h-first",
        policy: "",
        files: &[(
            "a.cpp",
            "#include <stdlib.h>\n\
             #include <string.h>\n\
             #include <cstdlib>\n\
             #include <cstring>\n\
             namespace legacy { inline void *f(unsigned long n) { void *p = std::malloc(n); std::memcpy(p, p, 0); return p; } }\n\
             int main() { std::free(legacy::f(4)); return 0; }\n",
        )],
        observers: None,
    },
    // LLVM ScaledNumber.h: a dependent template-id of a staying class template in moving code (resolved row: Replace; dependent row: Keep vote).
    Fr2Probe {
        name: "b47-dependent-template-id-staying",
        policy: "stay legacy::Box",
        files: &[(
            "a.cpp",
            "namespace legacy { template <class T> struct Box { T v; }; }\n\
                 namespace legacy { template <class D> constexpr D get(const Box<D> &b) { return Box<D>(b).v; } }\n\
                 static_assert(legacy::get(legacy::Box<int>{3}) == 3);\n\
                 ",
        )],
        observers: None,
    },
    // LLVM std::malloc -> ::malloc: R2(a) ignores a qualified name found through a using-declaration; R3 respells to the target's home, which sees overloads the using-declaration did not.
    Fr2Probe {
        name: "b48-using-decl-overload-snapshot",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace other { constexpr int f(int) { return 1; } }\n\
                 namespace other2 { using other::f; }\n\
                 namespace other { constexpr int f(double) { return 2; } }\n\
                 namespace legacy { constexpr int g() { return other2::f(1.0); } }\n\
                 namespace stays { constexpr int h() { return other2::f(1.0); } }\n\
                 static_assert(legacy::g() == 1);\n\
                 static_assert(stays::h() == 1);\n\
                 ",
        )],
        observers: None,
    },
    // Q3: an alias declared after the use, in another block of the same namespace; the dependency declares acme::sub.
    Fr2Probe {
        name: "b40-alias-declared-after-use",
        policy: "",
        files: &[
            (
                "dep/a.h",
                "#pragma once\n\
                 namespace acme { namespace sub { constexpr int y = 7; } }\n\
                 ",
            ),
            (
                "a.cpp",
                "#include \"dep/a.h\"\n\
                 namespace sub { constexpr int y = 99; }\n\
                 namespace legacy { namespace det { constexpr int y = 6; } }\n\
                 namespace legacy { constexpr int f() { return sub::y; } }\n\
                 namespace legacy { namespace sub = det; }\n\
                 static_assert(legacy::f() == 99);\n\
                 ",
            ),
        ],
        observers: None,
    },
    // Q3: relative alias through an inline namespace, in a staying function.
    Fr2Probe {
        name: "b41-inline-ns-relative-alias-staying",
        policy: "stay legacy::f()",
        files: &[(
            "a.cpp",
            "namespace legacy { inline namespace v1 { namespace sub { constexpr int y = 6; } } }\n\
                 namespace sub { constexpr int y = 99; }\n\
                 namespace legacy { inline namespace v1 { constexpr int f() { namespace S = sub; return S::y; } } }\n\
                 static_assert(legacy::f() == 6);\n\
                 ",
        )],
        observers: None,
    },
    // Q3: b15 through an absolute alias: the directive's namespace merges with the dependency's acme::sub.
    Fr2Probe {
        name: "b42-directive-to-absolute-alias-moved",
        policy: "",
        files: &[
            (
                "dep/a.h",
                "#pragma once\n\
                 namespace acme { namespace sub { constexpr int w = 99; } }\n\
                 ",
            ),
            (
                "a.cpp",
                "#include \"dep/a.h\"\n\
                 constexpr int w = 5;\n\
                 namespace legacy { namespace sub { constexpr int y = 6; } namespace A = ::legacy::sub; }\n\
                 namespace legacy { constexpr int f() { using namespace A; return w + y; } }\n\
                 static_assert(legacy::f() == 11);\n\
                 ",
            ),
        ],
        observers: None,
    },
    // Q4: dependent base, this->f, T::template f, Base<T>::template k with a staying base.
    Fr2Probe {
        name: "b43-dependent-base-this-template",
        policy: "stay legacy::Base",
        files: &[(
            "a.cpp",
            "namespace legacy { template <class T> struct Base { constexpr int h() const { return 1; } template <class U> static constexpr int k() { return 2; } }; }\n\
                 namespace legacy { template <class T> struct D : Base<T> { constexpr int f() const { return this->h() + Base<T>::template k<int>() + T::template k<int>(); } }; }\n\
                 struct P { template <class U> static constexpr int k() { return 4; } };\n\
                 static_assert(legacy::D<P>{}.f() == 7);\n\
                 ",
        )],
        observers: None,
    },
    // LLVM ScaledNumber.h:720 (SCALED_NUMBER_BOP): a staying class template
    // named in a macro body expanded in moving code.
    Fr2Probe {
        name: "b49-macro-body-dependent-template-id-staying",
        policy: "stay legacy::Box",
        files: &[(
            "a.cpp",
            "namespace legacy { template <class T> struct Box { T v; }; }\n\
             namespace legacy {\n\
             #define BOP(op) template <class D> constexpr Box<D> operator op(const Box<D> &a, const Box<D> &b) { return Box<D>{a.v op b.v}; }\n\
             BOP(+)\n\
             BOP(-)\n\
             #undef BOP\n\
             }\n\
             static_assert((legacy::Box<int>{3} - legacy::Box<int>{1}).v == 2);\n",
        )],
        observers: None,
    },
    // b49 without the macro: an operator template found by ADL only, its
    // class staying; plus a global fallback that makes the change silent.
    Fr2Probe {
        name: "b50-operator-adl-class-stays",
        policy: "stay legacy::Box",
        files: &[(
            "a.cpp",
            "namespace legacy { template <class T> struct Box { T v; }; }\n\
             template <class T> constexpr T operator-(T, T) { return T{0}; }\n\
             namespace legacy { template <class D> constexpr Box<D> operator-(const Box<D> &a, const Box<D> &b) { return Box<D>{a.v - b.v}; } }\n\
             constexpr int k() { return (legacy::Box<int>{3} - legacy::Box<int>{1}).v; }\n\
             static_assert(k() == 2);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "b51-operator-adl-only-class-stays",
        policy: "stay legacy::Box",
        files: &[(
            "a.cpp",
            "namespace legacy { template <class T> struct Box { T v; }; }\n\
             namespace legacy { template <class D> constexpr Box<D> operator-(const Box<D> &a, const Box<D> &b) { return Box<D>{a.v - b.v}; } }\n\
             constexpr int k() { return (legacy::Box<int>{3} - legacy::Box<int>{1}).v; }\n\
             static_assert(k() == 2);\n",
        )],
        observers: None,
    },
    // Role::UdSuffix is `is_other_package_role` -> NotApplicable.
    Fr2Probe {
        name: "b52-udl-staying-global-fallback",
        policy: "stay legacy::operator\"\"_x(unsigned long long)",
        files: &[(
            "a.cpp",
            "constexpr int operator\"\"_x(unsigned long long) { return 2; }\n\
             namespace legacy { constexpr int operator\"\"_x(unsigned long long) { return 1; } }\n\
             namespace legacy { constexpr int f() { return 5_x; } }\n\
             static_assert(legacy::f() == 1);\n",
        )],
        observers: None,
    },
    // LLVM MemAlloc.h: an owned header read owned in one observer and read
    // through a read-only header in another (per-inclusion read-only).
    Fr2Probe {
        name: "b53-owned-header-via-ro-header-using-qualified",
        policy: "",
        files: &[
            (
                "h.h",
                "#pragma once\n\
                 namespace other { constexpr int f(int) { return 1; } }\n\
                 namespace other2 { using other::f; }\n\
                 namespace legacy { constexpr int g() { return other2::f(1); } }\n",
            ),
            ("dep/ro.h", "#pragma once\n#include \"h.h\"\n"),
            ("a.cpp", "#include \"h.h\"\nstatic_assert(legacy::g() == 1);\n"),
            ("b.cpp", "#include \"ro.h\"\nstatic_assert(legacy::g() == 1);\n"),
        ],
        observers: Some(&[("a.cpp", &[]), ("b.cpp", &[])]),
    },
    Fr2Probe {
        name: "b54-owned-header-via-ro-header-staying-callee",
        policy: "stay legacy::helper()",
        files: &[
            (
                "h.h",
                "#pragma once\n\
                 namespace legacy { constexpr int helper() { return 1; } }\n\
                 namespace legacy { constexpr int g() { return helper(); } }\n",
            ),
            ("dep/ro.h", "#pragma once\n#include \"h.h\"\n"),
            ("a.cpp", "#include \"h.h\"\nstatic_assert(legacy::g() == 1);\n"),
            ("b.cpp", "#include \"ro.h\"\nstatic_assert(legacy::g() == 1);\n"),
        ],
        observers: Some(&[("a.cpp", &[]), ("b.cpp", &[])]),
    },
    Fr2Probe {
        name: "b27-pasted-qualified-needs-edit",
        policy: "",
        files: &[(
            "a.cpp",
            "#define CAT(a, b) a##b\n\
             namespace legacy { constexpr int mover() { return 1; } }\n\
             constexpr int k() { return legacy::CAT(mov, er)(); }\n\
             static_assert(k() == 1);\n",
        )],
        observers: None,
    },
];

/// What each probe gives: `(name, state, refusals, post-image overrides)`.
#[allow(clippy::type_complexity)]
const FR2_EXPECT: &[(&str, &str, &[&str], &[(&str, &str)])] = &[
    (
        "c25-dependent-qualified-through-shadow-alone",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"namespace other { constexpr int g(int) { return 1; } constexpr int g(double) { return 2; } }
namespace wrap { using ::other::g; }
namespace acme { template <class T> constexpr int m(T t) { return wrap::g(t); } }
static_assert(acme::m(0) == 1);
",
        )],
    ),
    (
        "c24-shadow-scope-under-from-entity-stays",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"constexpr int isal(int c) { return c + 1; }
namespace acme { namespace wrap { using ::isal; template <class C> constexpr int isal(C, long) { return 0; } } }
namespace stays { constexpr int h() { return acme::wrap::isal(1); } }
static_assert(stays::h() == 2);
",
        )],
    ),
    (
        "c22-shadow-beside-template-overload",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"constexpr int isal(int c) { return c + 1; }
namespace wrap { using ::isal; template <class C> constexpr int isal(C, long) { return 0; } }
namespace acme { constexpr int m() { return wrap::isal(2); } }
namespace stays { constexpr int h() { return wrap::isal(1); } }
static_assert(stays::h() == 2);
static_assert(acme::m() == 3);
",
        )],
    ),
    (
        "c23-dependent-qualified-through-shadow",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"namespace other { constexpr int g(int) { return 1; } }
namespace wrap { using ::other::g; template <class T> constexpr int g(T, long) { return 0; } }
namespace acme { template <class T> constexpr int m(T t) { return wrap::g(t); } }
namespace stays { template <class T> constexpr int h(T t) { return wrap::g(t); } }
static_assert(acme::m(0) == 1);
static_assert(stays::h(0) == 1);
",
        )],
    ),
    (
        "c19-untouched-qualified-captured-identifier",
        "verified",
        &[],
        &[(
            "a.cpp",
            r#"#include "dep/d.h"
namespace other { constexpr int f(int) { return 1; } }
namespace other3 { constexpr int f(double) { return 2; } }
namespace other2 { using namespace other; using namespace other3; }
namespace acme { constexpr int m() { return 3 + acme::other2; } }
namespace stays {
constexpr int h() { return other2::f(1) + other2::f(1.0); }
template <class T> constexpr int d(T t) { return other2::f(t); }
}
static_assert(stays::h() == 3);
static_assert(stays::d(0) == 1);
static_assert(acme::m() == 3);
"#,
        )],
    ),
    (
        "c18-untouched-qualified-through-directive",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"namespace other { constexpr int f(int) { return 1; } }
namespace other3 { constexpr int f(double) { return 2; } }
namespace other2 { using namespace other; using namespace other3; }
namespace acme { constexpr int m() { return 3; } }
namespace stays {
constexpr int h() { return other2::f(1) + other2::f(1.0); }
template <class T> constexpr int d(T t) { return other2::f(t); }
}
static_assert(stays::h() == 3);
static_assert(stays::d(0) == 1);
static_assert(acme::m() == 3);
",
        )],
    ),
    (
        "c20-moved-qualifier-through-directive",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"namespace other { constexpr int f() { return 1; } }
namespace acme { namespace sub2 { using namespace ::other; } constexpr int k() { return 0; } }
constexpr int h() { return other::f(); }
static_assert(h() == 1);
static_assert(acme::k() == 0);
",
        )],
    ),
    (
        "c11-r2c-keep-in-shared-macro-body",
        "refused",
        &["refuse(contested) a.cpp:1:17 pin legacy::a()"],
        &[],
    ),
    (
        "c12-no-found-set-keep-in-shared-macro-body",
        "refused",
        &["refuse(contested) a.cpp:1:17 pin legacy::a()"],
        &[],
    ),
    (
        "c13-using-decl-split",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"namespace legacy { constexpr int f(int) { return 1; } }
namespace acme { constexpr int f(double) { return 2; } }
namespace stays { using legacy::f; constexpr int g() { return acme::f(1.0); } }
static_assert(stays::g() == 2);
",
        )],
    ),
    (
        "c14-using-decl-merge",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:25 pin legacy::f(int)"],
        &[],
    ),
    (
        "c15-dep-empty-set-moved-ctx-gain",
        "refused",
        &["refuse(dependent) a.cpp:3:72 pin legacy::call"],
        &[],
    ),
    ("c16-directive-chain", "refused", &["refuse(unsupported_role) a.cpp:4:36 pin legacy::m"], &[]),
    (
        "c17-alias-chain",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"namespace sub2 { namespace in { constexpr int y = 99; } }
namespace legacy { namespace det { namespace sub2 { namespace in { constexpr int y = 6; } } } }
namespace acme { using namespace ::legacy::det; constexpr int m = 1; }
namespace legacy { namespace A1 = sub2; constexpr int k = 0; }
namespace legacy { constexpr int f() { namespace S = A1::in; return legacy::det::sub2::in::y; } }
static_assert(legacy::f() == 6);
",
        )],
    ),
    (
        "c09-dep-operator-moved-ctx-gain",
        "refused",
        &["refuse(dependent) a.cpp:5:60 pin legacy::operator==(const util::V &, long), legacy::eq"],
        &[],
    ),
    (
        "c10-operator-moved-ctx-gain",
        "refused",
        &[
            "refuse(unsupported_role) a.cpp:5:39 pin legacy::operator==(const util::V &, long), legacy::eq()",
        ],
        &[],
    ),
    (
        "c01-inc-out-of-line-def",
        "refused",
        &[
            "refuse(crossing) x.inc:1:5 pin legacy::sys::f()",
            "refuse(crossing) x.inc:2:5 pin legacy::sys::g()",
            "refuse(unsupported_role) a.cpp:2:17 pin legacy::sys::f(), legacy::sys::g()",
        ],
        &[],
    ),
    (
        "c02-out-of-line-def-same-file",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:17 pin legacy::sys::f(), legacy::sys::g()"],
        &[],
    ),
    ("c03-dep-operator-adl-gain", "refused", &["refuse(dependent) a.cpp:4:77 pin legacy::K"], &[]),
    (
        "c04-nondep-operator-adl-gain",
        "refused",
        &["refuse(unsupported_role) a.cpp:4:67 pin legacy::K"],
        &[],
    ),
    (
        "c05-untouched-dependent-base-using",
        "verified",
        &[],
        &[(
            "a.cpp",
            r#"#include "u.h"
namespace acme { struct K {}; }
static_assert(util::D<acme::K>{}.pre(3));
static_assert(util::D<acme::K>::w == 1);
"#,
        )],
    ),
    (
        "c06-moving-dependent-base-using",
        "refused",
        &[
            "refuse(dependent) a.cpp:6:12 pin legacy::D",
            "refuse(dependent) a.cpp:7:20 pin legacy::D",
            "refuse(dependent) a.cpp:7:38 pin legacy::D",
            "refuse(unsupported_role) a.cpp:3:31 pin legacy::D, legacy::K",
            "refuse(unsupported_role) a.cpp:4:7 pin legacy::D, legacy::K",
            "refuse(unsupported_role) a.cpp:5:16 pin legacy::D, legacy::K",
        ],
        &[],
    ),
    (
        "c07-inc-reference-not-decl",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:17 pin legacy::sys::f()"],
        &[],
    ),
    (
        "c08-header-out-of-line-def",
        "refused",
        &["refuse(crossing) x.h:1:5 pin legacy::sys::f()"],
        &[],
    ),
    (
        "b01-arg-qualifier-body-name",
        "refused",
        &["refuse(contested) a.cpp:1:18 pin legacy::x"],
        &[],
    ),
    ("b02-include-twice-macros", "refused", &["refuse(contested) v.inc:1:29 pin legacy::val"], &[]),
    (
        "b03-three-configs",
        "refused",
        &[
            "refuse(contested) h.h:8:30 pin legacy::val()",
            "refuse(unsupported_role) h.h:6:17 pin legacy::val()",
        ],
        &[],
    ),
    (
        "b10-alias-via-abs-directive-other-block",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"namespace sub2 { constexpr int y = 99; }
namespace legacy { namespace det { namespace sub2 { constexpr int y = 6; } } }
namespace acme { using namespace ::legacy::det; constexpr int m = 1; }
namespace legacy { constexpr int f() { namespace S = sub2; return legacy::det::sub2::y; } }
static_assert(legacy::f() == 6);
",
        )],
    ),
    (
        "b11-ns-alias-via-abs-directive-other-block",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"namespace sub2 { constexpr int y = 99; }
namespace legacy { namespace det { namespace sub2 { constexpr int y = 6; } } }
namespace acme { using namespace ::legacy::det; constexpr int m = 1; }
namespace legacy { namespace S = sub2; constexpr int f() { return legacy::det::sub2::y; } }
static_assert(legacy::f() == 6);
",
        )],
    ),
    (
        "b12-blockscope-using-decl-moving-class",
        "verified",
        &[],
        &[(
            "a.cpp",
            r#"#include "dep/a.h"
namespace legacy { namespace sub { constexpr int y = 6; } }
namespace acme { struct C { static constexpr int m() { using legacy::sub::y; return y; } }; }
static_assert(acme::C::m() == 6);
"#,
        )],
    ),
    ("b13-blockscope-fn-redecl", "verified", &[], &[]),
    (
        "b14-alias-to-moving-alias",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:34 pin legacy::A"],
        &[],
    ),
    (
        "b15-moved-relative-directive-hides-global",
        "refused",
        &["refuse(unsupported_role) a.cpp:4:56 pin legacy::f()"],
        &[],
    ),
    (
        "b16-alias-in-macro",
        "verified",
        &[],
        &[(
            "a.cpp",
            r#"#include "dep/a.h"
#define MKALIAS namespace S = sub;
namespace legacy { namespace sub { constexpr int y = 6; } }
namespace acme { MKALIAS constexpr int f() { return legacy::sub::y; } }
static_assert(acme::f() == 6);
"#,
        )],
    ),
    ("b17-alias-header-owned-and-ro", "refused", &["refuse(contested) al.h:2:29 pin none"], &[]),
    (
        "b20-dependent-adl-empty-found-set",
        "refused",
        &["refuse(dependent) a.cpp:4:53 pin legacy::K"],
        &[],
    ),
    (
        "b21-adl-only-each-root",
        "refused",
        &["refuse(unsupported_role) a.cpp:5:28 pin legacy::K, legacy::adl(legacy::K)"],
        &[],
    ),
    (
        "b22-adl-only-untouched-in-moved",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"namespace other { struct O {}; constexpr int adl(O) { return 2; } }
namespace acme { constexpr int f() { return adl(other::O{}); } }
static_assert(acme::f() == 2);
",
        )],
    ),
    (
        "b23-using-dependent-member",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"namespace legacy { constexpr int g() { return 1; } }
namespace acme {
template <class T> struct B { constexpr int g() const { return 5; } };
template <class T> struct D : B<T> { using B<T>::g; constexpr int h() const { return g() + legacy::g(); } };
}
static_assert(acme::D<int>{}.h() == 6);
",
        )],
    ),
    (
        "b24-both-relative-directive-pins",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:36 pin legacy::f()"],
        &[],
    ),
    (
        "b25-member-template-args",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"namespace acme { struct Mine { static constexpr int v = 3; }; }
namespace legacy { struct H { template <class T> constexpr int get() const { return T::v; } template <class T> static constexpr int sget() { return T::v; } }; }
namespace legacy { constexpr int g() { return H{}.get<acme::Mine>() + H::sget<acme::Mine>() + H{}.template get<acme::Mine>(); } }
static_assert(legacy::g() == 9);
",
        )],
    ),
    ("b26-pasted-name-needs-edit", "refused", &["refuse(pasted) a.cpp:4:47 pin legacy::f()"], &[]),
    (
        "b30-friend-in-class-template",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"namespace acme { namespace details {
template <class T> struct Q { int v; friend constexpr Q operator-(Q a, Q b) { return {a.v - b.v}; } };
} }
constexpr int k() { return (acme::details::Q<int>{3} - acme::details::Q<int>{1}).v; }
static_assert(k() == 2);
",
        )],
    ),
    (
        "b31-friend-in-class",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"namespace acme { namespace details {
struct Q { int v; friend constexpr Q operator-(Q a, Q b) { return {a.v - b.v}; } };
} }
constexpr int k() { return (acme::details::Q{3} - acme::details::Q{1}).v; }
static_assert(k() == 2);
",
        )],
    ),
    (
        "b32-friend-template-in-crtp-base",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"namespace acme { namespace details {
template <class L, class V> class B { protected: V q; public: constexpr B(V x) : q(x) {}
friend constexpr L operator-(const L &a, const L &b) { return L(a.q - b.q); }
template <class U = V> friend constexpr L operator-(const L &a) { return L(-a.q); }
constexpr V get() const { return q; } };
}
struct E : details::B<E, int> { constexpr E(int x) : B(x) {} };
}
constexpr int k() { return (-(acme::E(3) - acme::E(1))).get(); }
static_assert(k() == -2);
",
        )],
    ),
    (
        "b45-std-malloc-cstdlib",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"#include <cstdlib>
#include <cstring>
#include <cstddef>
namespace acme { inline void *f(unsigned long n) { void *p = std::malloc(n); std::memcpy(p, p, 0); return p; } }
namespace acme { constexpr unsigned long a = alignof(std::max_align_t); }
int main() { std::free(acme::f(4)); return acme::a == 0; }
",
        )],
    ),
    (
        "b46-std-malloc-string-h-first",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"#include <stdlib.h>
#include <string.h>
#include <cstdlib>
#include <cstring>
namespace acme { inline void *f(unsigned long n) { void *p = std::malloc(n); std::memcpy(p, p, 0); return p; } }
int main() { std::free(acme::f(4)); return 0; }
",
        )],
    ),
    (
        "b47-dependent-template-id-staying",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"namespace legacy { template <class T> struct Box { T v; }; }
namespace acme { template <class D> constexpr D get(const legacy::Box<D> &b) { return legacy::Box<D>(b).v; } }
static_assert(acme::get(legacy::Box<int>{3}) == 3);
",
        )],
    ),
    (
        "b48-using-decl-overload-snapshot",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"namespace other { constexpr int f(int) { return 1; } }
namespace other2 { using other::f; }
namespace other { constexpr int f(double) { return 2; } }
namespace acme { constexpr int g() { return other2::f(1.0); } }
namespace stays { constexpr int h() { return other2::f(1.0); } }
static_assert(acme::g() == 1);
static_assert(stays::h() == 1);
",
        )],
    ),
    (
        "b40-alias-declared-after-use",
        "verified",
        &[],
        &[(
            "a.cpp",
            r#"#include "dep/a.h"
namespace sub { constexpr int y = 99; }
namespace acme { namespace det { constexpr int y = 6; } }
namespace acme { constexpr int f() { return sub::y; } }
namespace acme { namespace sub = det; }
static_assert(acme::f() == 99);
"#,
        )],
    ),
    (
        "b41-inline-ns-relative-alias-staying",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:76 pin legacy::sub::y"],
        &[],
    ),
    (
        "b42-directive-to-absolute-alias-moved",
        "refused",
        &[
            "refuse(unsupported_role) a.cpp:3:73 pin legacy::sub::y, legacy::A",
            "refuse(unsupported_role) a.cpp:4:56 pin legacy::sub::y, legacy::A",
        ],
        &[],
    ),
    (
        "b43-dependent-base-this-template",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"namespace legacy { template <class T> struct Base { constexpr int h() const { return 1; } template <class U> static constexpr int k() { return 2; } }; }
namespace acme { template <class T> struct D : legacy::Base<T> { constexpr int f() const { return this->h() + legacy::Base<T>::template k<int>() + T::template k<int>(); } }; }
struct P { template <class U> static constexpr int k() { return 4; } };
static_assert(acme::D<P>{}.f() == 7);
",
        )],
    ),
    (
        "b49-macro-body-dependent-template-id-staying",
        "refused",
        &["refuse(unsupported_role) a.cpp:8:36 pin legacy::operator-"],
        &[],
    ),
    (
        "b50-operator-adl-class-stays",
        "refused",
        &["refuse(unsupported_role) a.cpp:4:49 pin legacy::operator-"],
        &[],
    ),
    (
        "b51-operator-adl-only-class-stays",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:49 pin legacy::operator-"],
        &[],
    ),
    (
        "b52-udl-staying-global-fallback",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:48 pin legacy::f()"],
        &[],
    ),
    ("b53-owned-header-via-ro-header-using-qualified", "verified", &[], &[]),
    ("b54-owned-header-via-ro-header-staying-callee", "verified", &[], &[]),
    (
        "b27-pasted-qualified-needs-edit",
        "refused",
        &["refuse(pasted) a.cpp:3:28 pin legacy::mover()"],
        &[],
    ),
];

/// ADL gaining a dependency's candidate (residual risk of ruling 9,
/// closed in fix round 2): `K` moves into `acme`, where a dependency
/// declares a better `helper` (the capture source reports `helper`
/// captured, or the unit shows it). ADL post-image still reaches the moved callee, but also the
/// dependency's template, which would win: not proved found, so the call
/// refuses, pinning the moving associated class and callee.
#[test]
fn fr2_adl_gains_a_dependency_candidate_refuses() {
    let files = [
        (
            "dep/d.h",
            "#pragma once\n\
             namespace acme { template <class T> constexpr int helper(T, int) { return 2; } }\n",
        ),
        (
            "a.cpp",
            "#include \"dep/d.h\"\n\
             namespace legacy { struct K {}; constexpr int helper(K, long) { return 1; } }\n\
             constexpr int g(legacy::K k) { return helper(k, 0); }\n\
             static_assert(g(legacy::K{}) == 1);\n",
        ),
    ];
    let mut status = HashMap::new();
    status.insert(b"helper".to_vec(), CaptureStatus::Captured);
    let run = |capture: MapCapture| {
        let (edits, _, _, _, _) = run_engine_on_tu(
            "fr2-adl-gains",
            rule(),
            "",
            &files,
            "a.cpp",
            capture,
            DirectiveDecision::Untouched,
            None,
        );
        edits
            .claims
            .iter()
            .filter(|c| c.stance == slip_model::edits::Stance::Refuse)
            .map(|c| (c.lo, c.reason))
            .collect::<Vec<_>>()
    };
    let refused = run(MapCapture { status, ..Default::default() });
    let call = u64::try_from(files[1].1.find("helper(k").unwrap()).unwrap();
    assert_eq!(
        refused,
        vec![(call, slip_model::edits::Reason::UnsupportedRole)],
        "captured helper: the ADL call must refuse"
    );
    // Not captured: this unit shows the dependency's `acme::helper`, which is
    // enough (Slip runs no overload resolution to say it is not viable).
    assert_eq!(
        run(MapCapture::default()),
        vec![(call, slip_model::edits::Reason::UnsupportedRole)]
    );
}

// ---------------------------------------------------------------------------
// WP-195 fix round 3: re-check c's findings and this round's own variants,
// each a permanent test (operator rule of 2026-11-30). Where Slip cannot see
// (a Kiln query it does not have yet), the engine refuses with a named cause
// (`slip_refactor::requalify::cause`), written as the claim's note and
// counted in `m4.r1a.cause.*`.

/// The `m4.r1a.cause.*` counters a probe's `a.cpp` gives, run through the
/// engine with an empty capture source.
fn fr3_causes(name: &str) -> BTreeMap<String, u64> {
    let p = probe(name);
    let counters = run_engine_on_tu(
        &format!("fr3-cause-{name}"),
        rule_of(name),
        p.policy,
        p.files,
        "a.cpp",
        MapCapture::default(),
        DirectiveDecision::Untouched,
        None,
    )
    .3;
    counters
        .into_iter()
        .filter(|c| c.name.starts_with("m4.r1a.cause.") && c.value > 0)
        .map(|c| (c.name, c.value))
        .collect()
}

fn assert_cause(name: &str, cause: &str) {
    let got = fr3_causes(name);
    let want = slip_refactor::requalify::cause::counter_name(cause);
    assert!(got.contains_key(&want), "{name}: expected cause {cause}, got {got:?}");
}

/// WA-C2 (ruling 4, interim until Kiln Q2): a comparison operator (`==`
/// `!=` `<` `>` `<=` `>=` `<=>`) has rewritten and reversed candidates the
/// gain test does not ask about. When that test is consulted at all (an
/// operand's associated namespace changes, or the context moves into an
/// existing `to` namespace) the row refuses `kiln/operator-candidates`.
/// e01 (`!=` rewritten to a moving `operator==`; the dependency declares
/// `acme::operator!=`) and e02 (`<` rewritten to `<=>`; `acme::operator<`)
/// were accepted with a changed value. Variants: v2d (`>=` through a global
/// `<=>` from a moving context; `acme::operator>=`) and v2e (`!=` through a
/// global `==`; `acme::operator!=`), v2g (a dependent `t != 1` in a moving
/// template, rewritten to a global `operator==(G, long)`, where `acme`
/// declares `operator==(G, int)`) and v2h (the same, not dependent): each
/// gives a changed value after the move (`clang++-19`: the `static_assert`
/// fails). v2g and v2h are refused by the guard (the moved-context test
/// asks about the written `!=` only); v2d and v2e (the dependency declares
/// the written operator) and e03 (reversed `==`) were already refused by
/// FR2's gain tests. v2f (`+`, no rewritten form) is a control and stays
/// accepted.
#[test]
fn fr3_wa_c2_comparison_operators_refuse() {
    for n in [
        "e01-rewritten-ne-dep-gain",
        "e02-rewritten-lt-spaceship-dep-gain",
        "v2g-dependent-ne-rewritten-moving-ctx",
        "v2h-ne-rewritten-to-eq-moving-ctx",
    ] {
        fr2_run(n);
        assert_cause(n, "kiln/operator-candidates");
    }
    fr2_run("e03-reversed-eq-dep-gain");
    fr2_run("v2d-ge-rewritten-moving-ctx");
    fr2_run("v2e-ne-rewritten-moving-ctx");
    fr2_correct("v2f-plus-not-comparison-control");
    fr2_cured("v2d-ge-rewritten-moving-ctx", "stay legacy::k()");
}

/// WA-C3 (ruling 5, interim until Kiln Q1): the declared-names index answers
/// only for a namespace with no using-directive and no inline child (Kiln
/// records both); a question about any other refuses
/// `kiln/namespace-lookup`. e24 (a dependency's `namespace acme { using
/// namespace other; }` nominating a better `operator==`) was accepted with
/// a changed value. Variants, each accepted with a changed value without
/// the guard: v3e (`+` through the same directive), v3g (a dependent `==`
/// in a moving template), v3h (an ADL call reaching `acme`'s inline
/// namespace through a moving class). The controls e25 (using-declaration),
/// e26 (inline namespace) and e27 (direct declaration) stay refused; v3d
/// (`acme` declares something else) stays accepted.
#[test]
fn fr3_wa_c3_names_index_refuses_what_it_cannot_answer() {
    for n in [
        "e24-op-dep-directive-in-to",
        "v3e-plus-dep-directive-in-to",
        "v3g-dependent-op-dep-directive-in-to",
        "v3h-adl-call-dep-inline-in-to",
    ] {
        fr2_run(n);
        assert_cause(n, "kiln/namespace-lookup");
    }
    for n in
        ["e25-op-dep-using-decl-in-to", "e26-op-dep-inline-ns-in-to", "e27-op-dep-direct-control"]
    {
        fr2_run(n);
    }
    fr2_correct("v3d-plain-to-namespace-control");
    // The merged-names hazard (mutant G17): a moving `using namespace sub;`
    // whose `sub` merges with a dependency's `acme::sub` that holds a
    // using-directive (v3i) or an inline child (v3j) bringing a better `w`
    // (`clang++-19`: the moved `acme::k()` gives 2, not 1). v3k: `acme::sub`
    // plain, accepted.
    for n in [
        "v3i-directive-merges-to-ns-with-directive",
        "v3j-directive-merges-to-ns-with-inline-child",
    ] {
        fr2_run(n);
        assert_cause(n, "kiln/namespace-lookup");
    }
    fr2_correct("v3k-directive-merges-plain-to-ns-control");
}

/// WA-C4 (ruling 6): until WP-194's wraps, a `Mixed` block is renamed
/// whole (WP-193 N-D2), and aliases and using-declarations are never
/// wrapped (WP-194 M6), so a stay on an alias whose block also holds a
/// mover is not honoured. Such a stay refuses `stay_not_honoured`, pinning
/// the block's movers, and the cures converge. e08 (an alias that moves
/// with its block) pins the alias and the block's mover; e08c (FR2's own
/// cure, `stay legacy::A`) was accepted with a changed value and now
/// refuses, pinning `legacy::m`, whose stay converges (`NoEdit`: every unit
/// stays, N-C2); e08f (a stayed alias nothing uses) was silently dropped
/// and is refused by the alias's own target row; variant v4d (a stayed
/// alias used inside its block) is refused at that row too. e08d
/// (the alias alone in its block) stays accepted. The other units' variants
/// are carried: [`fr3_carried_nd2_stayers_in_a_mixed_block_today`].
#[test]
fn fr3_wa_c4_unhonoured_stays_refuse_and_cures_converge() {
    fr2_run("e08-directive-through-moving-alias");
    fr2_cured("e08-directive-through-moving-alias", "stay legacy::A\nstay legacy::m");
    for n in [
        "e08c-directive-through-moving-alias-cured",
        "e08f-alias-mixed-block-no-use",
        "v4d-alias-stay-used-unqualified-in-block",
    ] {
        fr2_run(n);
        assert_cause(n, "stay_not_honoured");
        fr2_cured(n, "stay legacy::m");
    }
    fr2_correct("e08d-alias-own-block-stay");
    // Using-declarations (mutant G07): a stayed `using ::other::g;` in a
    // block that also holds a mover is renamed with it (WP-194 M6 never
    // wraps it); v4e (`legacy::g()` kept: `clang++-19`, no member named
    // `g` in `legacy`), v4f (no use) and v4g (used in its block) refuse at
    // the using-declaration's own row, pinning the block's movers; staying
    // `legacy::m` converges. v4h (its own block) is honoured.
    for n in [
        "v4e-using-decl-stay-mixed-block-qualified-use",
        "v4f-using-decl-stay-mixed-block-no-use",
        "v4g-using-decl-stay-mixed-block-used-in-block",
    ] {
        fr2_run(n);
        assert_cause(n, "stay_not_honoured");
        fr2_cured(n, "stay legacy::m");
    }
    fr2_correct("v4h-using-decl-stay-own-block");
    // An alias or using-declaration in an unnamed namespace of a moving
    // block moves with it (mutant G10's unkeyed-unit gate): accepted.
    fr2_correct("v4i-alias-in-unnamed-ns-moving-block");
    fr2_correct("v4j-using-in-unnamed-ns-moving-block");
}

/// WA-C4's variants outside the ruling's scope (the 193/194 note in
/// `docs/wp/WP-195.md`): a stayed function (v4a), a stayed function beside
/// a moving alias (v4b) and a stayed class (v4c) in a mixed block. WP-193
/// writes M3's rename half only, so the stayer is renamed with its block
/// and the post did not compile (`clang++-19`: `no member named 'f' in
/// namespace 'legacy'`) until WP-194's wraps. Fix round 4 (N-D2 guard):
/// the rows naming or written in the stayer refuse `stay_not_honoured`,
/// pinning the block's movers; staying them converges. (The WP-194 world,
/// accepted and compiling, is `wp194_world_honoured_stays`.)
#[test]
fn fr3_carried_nd2_stayers_in_a_mixed_block_today() {
    for n in [
        "v4a-mixed-block-stayed-function",
        "v4b-alias-moves-block-stays",
        "v4c-mixed-block-stayed-class",
    ] {
        let p = probe(n);
        let res = run_inline_case(n, rule(), p.policy, p.files, &[], "refused", &[], None).unwrap();
        let set = res.edit_set.as_ref().expect("edit set");
        assert_eq!(set.state, SetState::Refused, "{n}: {}", res.summary());
        assert_cause(n, "stay_not_honoured");
        let cure = nd2_cure(&res);
        assert!(!cure.is_empty(), "{n}: pin none: {}", res.summary());
        fr2_cured(n, &cure);
    }
}

/// The expectations fix round 4 flipped to refusals, as they were: the
/// WP-194 world, where a stay in a moving block is honoured by the wraps
/// (N-D2). Runs once the wraps are wired to the CLI and the guard (ledger
/// row 96) is removed.
#[allow(clippy::type_complexity)]
const WP194_WORLD_EXPECT: &[(&str, &str, &[&str], &[(&str, &str)])] = &[(
    "c06-moving-dependent-base-using",
    "refused",
    &[
        "refuse(dependent) a.cpp:6:12 pin legacy::D",
        "refuse(dependent) a.cpp:7:20 pin legacy::D",
        "refuse(dependent) a.cpp:7:38 pin legacy::D",
    ],
    &[],
)];

/// The b41 expectation before fix round 4's M4-R4 guard: the alias `S =
/// sub` reaches the global `::sub` and is unused once `S::y` is respelled.
/// Runs once M4-R4 retargets a dangling directive or alias target.
#[allow(clippy::type_complexity)]
const M4R4_WORLD_EXPECT: &[(&str, &str, &[&str], &[(&str, &str)])] = &[(
    "b41-inline-ns-relative-alias-staying",
    "verified",
    &[],
    &[(
        "a.cpp",
        r"namespace acme { inline namespace v1 { namespace sub { constexpr int y = 6; } } }
namespace sub { constexpr int y = 99; }
namespace legacy { inline namespace v1 { constexpr int f() { namespace S = sub; return acme::sub::y; } } }
static_assert(legacy::f() == 6);
",
    )],
)];

#[test]
#[ignore = "needs WP-194 wraps (N-D2)"]
fn wp194_world_honoured_stays() {
    for &(name, state, refusals, post) in WP194_WORLD_EXPECT {
        let p = probe(name);
        let res =
            run_inline_case(name, rule(), p.policy, p.files, post, state, refusals, None).unwrap();
        assert!(res.passed, "{name}: {}", res.summary());
    }
    let res = run_inline_case(
        "sf2-both-mixed-block-wp194",
        rule(),
        "stay legacy::hook(legacy::S)",
        &[("a.cpp", SF2_BOTH_MIXED)],
        &[],
        "refused",
        &["refuse(unsupported_role) a.cpp:6:33 pin legacy::caller()"],
        None,
    )
    .unwrap();
    assert!(res.passed, "{}", res.summary());
    for n in [
        "v4a-mixed-block-stayed-function",
        "v4b-alias-moves-block-stays",
        "v4c-mixed-block-stayed-class",
    ] {
        let p = probe(n);
        let res =
            run_inline_case(n, rule(), p.policy, p.files, &[], "verified", &[], None).unwrap();
        let set = res.edit_set.as_ref().expect("edit set");
        assert_eq!(set.state, SetState::Accepted, "{n}: {}", res.summary());
        assert_clang_runs_post(&res);
    }
}

#[test]
#[ignore = "needs M4-R4 retargeting"]
fn m4r4_world_retargeted_aliases() {
    for &(name, state, refusals, post) in M4R4_WORLD_EXPECT {
        let p = probe(name);
        let res =
            run_inline_case(name, rule(), p.policy, p.files, post, state, refusals, None).unwrap();
        assert!(res.passed, "{name}: {}", res.summary());
    }
}

/// The `stay` lines that cure `res`'s rendered refusals (their pins, from
/// the driver's lists).
fn nd2_cure(res: &CaseResult) -> String {
    let mut stays = BTreeSet::new();
    for pins in res.refusal_pins.values() {
        stays.extend(pins.iter().map(|p| format!("stay {p}")));
    }
    stays.into_iter().collect::<Vec<_>>().join("\n")
}

/// Applies the replace claims of `edits` to `src` (one file) and checks the
/// result with `clang++-19 -std=c++20 -fsyntax-only` (its `static_assert`s
/// are the probe's check).
fn fr3_assert_post_compiles(tag: &str, src: &str, edits: &slip_model::edits::Edits) {
    let mut reps: Vec<(usize, usize, String)> = edits
        .claims
        .iter()
        .filter(|c| c.stance == slip_model::edits::Stance::Replace)
        .map(|c| match &c.pieces[0] {
            Piece::Spelled { text, .. } => (
                usize::try_from(c.lo).unwrap(),
                usize::try_from(c.hi).unwrap(),
                String::from_utf8(text.clone()).unwrap(),
            ),
            other => panic!("{tag}: expected one spelled piece, got {other:?}"),
        })
        .collect();
    reps.sort_by_key(|r| std::cmp::Reverse(r.0));
    let mut post = src.to_owned();
    for (lo, hi, text) in reps {
        post.replace_range(lo..hi, &text);
    }
    let tree =
        Tree::new(&common::work_root(), &format!("clang-{tag}"), &[("a.cpp", post.as_bytes())])
            .unwrap();
    let out = Command::new("clang++-19")
        .args(["-std=c++20", "-fsyntax-only"])
        .arg(tree.root().join("a.cpp"))
        .output()
        .expect("clang++-19");
    assert!(out.status.success(), "{tag}: {post}\n{}", String::from_utf8_lossy(&out.stderr));
}

const FR3_K1: &str = "namespace sub { constexpr int y = 1; }\n\
namespace legacy { namespace sub { constexpr int y = 2; } }\n\
namespace acme { constexpr int g() { using namespace sub; return y; } }\n\
static_assert(acme::g() == 1);\n";

const FR3_K2: &str = "namespace sub { constexpr int y = 1; }\n\
namespace legacy { namespace sub { constexpr int y = 2; } }\n\
namespace acme { constexpr int g() { namespace S = sub; return S::y; } }\n\
static_assert(acme::g() == 1);\n";

const FR3_K3: &str = "namespace sub { namespace in { constexpr int y = 1; } }\n\
namespace legacy { namespace sub { namespace in { constexpr int y = 2; } } }\n\
namespace acme { constexpr int g() { using namespace sub::in; return y; } }\n\
static_assert(acme::g() == 1);\n";

const FR3_K4: &str = "namespace sub { constexpr int y = 1; }\n\
namespace legacy { namespace sub { constexpr int y = 2; } }\n\
namespace acme { namespace S = sub; constexpr int g() { return S::y; } }\n\
static_assert(acme::g() == 1);\n";

const FR3_K5: &str = "namespace sub { constexpr int y = 1; }\n\
namespace legacy { namespace sub { constexpr int y = 2; } }\n\
namespace acme { using namespace sub; }\n\
namespace acme { constexpr int g() { return y; } }\n\
static_assert(acme::g() == 1);\n";

const FR3_K10: &str = "namespace n { namespace sub { constexpr int y = 1; } }\n\
using namespace n;\n\
namespace legacy { namespace sub { constexpr int y = 2; } }\n\
namespace acme { constexpr int g() { using namespace sub; return y; } }\n\
static_assert(acme::g() == 1);\n";

const FR3_K11: &str = "namespace sub { constexpr int y = 1; }\n\
namespace legacy { namespace sub { constexpr int y = 2; } }\n\
namespace acme { template <class T> constexpr int g(T) { using namespace sub; return y; } }\n\
static_assert(acme::g(0) == 1);\n";

const FR3_K12: &str = "namespace sub { constexpr int y = 1; }\n\
namespace legacy { namespace sub { constexpr int y = 2; } }\n\
namespace acme { constexpr int g() { using namespace ::sub; return y; } }\n\
static_assert(acme::g() == 1);\n";

/// WA-C1 (ruling 3): a using-directive's or alias's target whose first
/// identifier is captured (`legacy::sub` arrives as `acme::sub` beside
/// code in a resident `acme` naming `sub`). It was kept, a silent `1 -> 2`
/// (K1-K5). Respelled from the root (`::sub`) when the found namespace is a
/// child of the global namespace (K1-K5, K11 in a template; the post-images
/// compile with their `static_assert`s); refused `captured_target` with
/// `pin none` otherwise (K10: `sub` was found through `using namespace n;`,
/// so `::sub` is not provably what the row found; no stay cures capture,
/// `09` §11.3). K12 (`::sub` already) is kept.
#[test]
fn fr3_wa_c1_captured_namespace_targets() {
    for (tag, src, want) in [
        ("fr3-k1", FR3_K1, &["::sub"][..]),
        ("fr3-k2", FR3_K2, &["::sub"][..]),
        ("fr3-k3", FR3_K3, &["::sub::in"][..]),
        ("fr3-k4", FR3_K4, &["::sub"][..]),
        ("fr3-k5", FR3_K5, &["::sub"][..]),
        ("fr3-k11", FR3_K11, &["::sub"][..]),
        ("fr3-k12", FR3_K12, &[][..]),
    ] {
        let edits = r5_run(tag, &[("a.cpp", src)], b"sub");
        assert_eq!(replaced_spelled_texts(&edits), want, "{tag}");
        assert!(
            edits.claims.iter().all(|c| c.stance != slip_model::edits::Stance::Refuse),
            "{tag}: {:?}",
            edits.claims
        );
        fr3_assert_post_compiles(tag, src, &edits);
    }
    let edits = r5_run("fr3-k10", &[("a.cpp", FR3_K10)], b"sub");
    assert!(replaced_spelled_texts(&edits).is_empty());
    let refused: Vec<_> = edits
        .claims
        .iter()
        .filter(|c| c.stance == slip_model::edits::Stance::Refuse)
        .map(|c| (c.reason, c.notes.clone()))
        .collect();
    assert_eq!(
        refused,
        [(slip_model::edits::Reason::UnsupportedRole, vec![b"captured_target".to_vec()])],
        "K10"
    );
}

/// SF-C3 (ruling 9): a name with no bytes to ask the capture source about is
/// never `Free`: a pasted name refuses (`kiln/unqualified-lookup`, `pin
/// none`) even untouched (b26; `fr2_wb6_pasted_names_refused_before_spelling`
/// asserts the rendered refusal).
///
/// The dependent path likewise (mutant G25): v8d's pasted dependent call
/// `P(w, x)(t)` in a moving template is judged both ways and refused
/// `pin none`; judged free only, it was kept.
#[test]
fn fr3_sf_c3_a_name_with_no_bytes_is_never_free() {
    assert_cause("b26-pasted-name-needs-edit", "kiln/unqualified-lookup");
    fr2_run("v8d-pasted-dependent-call-moving-template");
    assert_cause("v8d-pasted-dependent-call-moving-template", "kiln/unqualified-lookup");
}

/// SF-C2 (ruling 8, mutant C1): a directive whose target merges with a
/// dependency's namespace is a hazard when an entity-less (dependent) row
/// is spelled like a name the merged namespace declares: `w(t)` in a moving
/// template beside `using namespace sub;`, where a resident
/// `acme::sub` declares a `w` template (`clang++-19`: the moved `acme::k(0)`
/// gives 2, not 1). It refuses; skipping the entity-less row kept it.
/// Mutant C4: a pasted `+=` (`a +##= b`) in a moving context, where the
/// dependency's `acme` declares a better `operator+=`: an operator with no
/// bytes counts as declared there (refused); counting it as not declared
/// kept it with a changed value.
/// Mutant G18: a row with no bytes anywhere in the unit counts as spelling
/// a merged name (it could be any name). v3n's pasted `P(l, x)` names a
/// local, which no directive can hide, so this refusal is the fail-closed
/// side (an over-refusal), asserted so that dropping such rows is seen; a
/// pasted name that does need a decision is refused at its own row as well
/// (SF-C3).
#[test]
fn fr3_sf_c2_entity_less_and_pasted_rows_fail_closed() {
    fr2_run("c1-merged-hazard-dependent-row");
    fr2_run("c4-pasted-operator-moving-ctx");
    fr2_run("v3n-directive-merges-pasted-local-use");
}

/// Drives a `RequalifyEngine` over `a.cpp` (folded with no policy) and
/// returns what `probe` reports: the MF-C2 tests fabricate rows Kiln no
/// longer gives (a using-declaration with no shadow recorded).
fn run_fabricated<F>(tag: &str, src: &'static str, probe: F) -> Vec<String>
where
    F: for<'x, 'u, 'k, 'b> FnOnce(
            &mut RequalifyEngine<'x, 'u, 'k, 'b, TestStore>,
            &slip_kiln::Unit<'u>,
        ) -> Vec<String>
        + Send
        + 'static,
{
    let files = [("a.cpp", src.as_bytes())];
    let tree = Tree::new(&common::work_root(), tag, &files).unwrap();
    let root_str = tree.root().to_string_lossy().into_owned();
    let ownership = Ownership {
        owned: vec![root_str.as_bytes().to_vec()],
        readonly: Vec::new(),
        rebuilt: Vec::new(),
    };
    let obs = tree.observer("a.cpp", "c++20", &[&format!("-I{root_str}")]);
    let mut store = TestStore::default();
    let (obs_c, own_c, r) = (obs.clone(), ownership.clone(), rule());
    let (mut shard0, facts) = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            slip_kiln::parse_observer_with(&obs_c, Phase::Map, 0, opts, |unit| {
                let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                extract_facts(unit, &r, &own_c, &sp)
            })
        })
        .unwrap()
        .join()
        .unwrap()
        .unwrap();
    shard0.facts = Some(publish_facts(&facts.unwrap().unwrap(), &mut store).unwrap());
    let mem_files = TestFiles(BTreeMap::from([(
        format!("{root_str}/a.cpp").into_bytes(),
        src.as_bytes().to_vec(),
    )]));
    let folded = fold(
        &TestShards(vec![(obs.id, shard0.to_bytes())]),
        &store,
        &mem_files,
        &mut FoldOptions::new(rule()),
    )
    .unwrap();
    let parts = TestStore(folded.parts_bytes.clone());
    let basis_root = folded.basis.clone();
    let (obs_c, own_c, r) = (obs.clone(), ownership.clone(), rule());
    std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            let (_, out) = slip_kiln::parse_observer_with(&obs_c, Phase::Map, 1, opts, |unit| {
                let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                let input = slip_digest::Input {
                    ast: unit.ast(),
                    sm: unit.sm(),
                    subject_path: &sp,
                    inclusions: unit.inclusions(),
                };
                let mut keys = Keys::new(&input);
                let mut basis = BasisLookup::new(&basis_root, &parts);
                let mut cap = TestEmptyCapture;
                let mut dirs = UntouchedDirectives;
                let mut als = UntouchedAliases;
                let mut engine = RequalifyEngine::new(
                    unit, &r, &own_c, &mut keys, &mut basis, &sp, &mut cap, &mut dirs, &mut als,
                )
                .unwrap();
                probe(&mut engine, unit)
            })
            .unwrap();
            out.unwrap()
        })
        .unwrap()
        .join()
        .unwrap()
}

fn fr3_decision_text(d: &Decision) -> String {
    match d {
        Decision::Component => "component".to_owned(),
        Decision::Keep { .. } => "keep".to_owned(),
        Decision::Replace(r) => match &r.piece {
            Piece::Spelled { text, .. } => format!("replace {}", String::from_utf8_lossy(text)),
            other => format!("replace {other:?}"),
        },
        Decision::Refuse(r) => {
            let pins: Vec<&str> = r.pins.iter().map(|(_, n)| n.as_str()).collect();
            format!("refuse {:?} pin [{}] cause {:?}", r.reason, pins.join(", "), r.cause)
        }
    }
}

const FR3_SHADOW_SRC: &str = "constexpr int isal(int c) { return c + 1; }\n\
constexpr int isal(double) { return 0; }\n\
namespace wrap { using ::isal; }\n\
constexpr int g0() { return wrap::isal(1); }\n\
namespace legacy { constexpr int f() { return wrap::isal(1); } }\n\
template <class T> constexpr int g1(T t) { return wrap::isal(t); }\n\
namespace legacy { template <class T> constexpr int h(T t) { return wrap::isal(t); } }\n";

/// MF-C2 (ruling 2): Kiln records the using-shadow since WP-3719, so the
/// no-shadow fallbacks are gone; a found declaration reached through a
/// qualifier naming another namespace with no shadow recorded refuses
/// `kiln/missing-shadow`. The rows are fabricated (the shadow stripped;
/// `isal` is overloaded so that `wrap::isal(t)` is a dependent name with a
/// definition-context found set):
/// - F1 `wrap::isal(1)` in untouched code keeps (ruling 5; kills R5b);
/// - F2 the same in moving `legacy::f` refuses, pinning `legacy::f()`
///   (kills the guard's removal and R5d, the guard narrowed to
///   using-declaration rows);
/// - F3 the dependent `wrap::isal(t)` in an untouched template keeps
///   (kills R5c);
/// - F4 the same in moving `legacy::h` refuses `dependent`, pinning
///   `legacy::h`, cause `kiln/missing-shadow` (kills R5h and the dependent
///   guard's removal).
///
/// With the shadow Kiln records, every one keeps.
#[test]
fn fr3_missing_shadow_refuses() {
    let src = FR3_SHADOW_SRC;
    let mut offs: Vec<u32> = src
        .match_indices("isal(1)")
        .chain(src.match_indices("isal(t)"))
        .map(|(i, _)| u32::try_from(i).unwrap())
        .collect();
    offs.sort_unstable();
    let got = run_fabricated("fr3-missing-shadow", src, move |engine, unit| {
        let ast = unit.ast();
        let sm = unit.sm();
        let off = |loc| sm.offset_of(loc).map(|(_, o)| o);
        let mut out = Vec::new();
        for r in written::all_written_refs(unit) {
            let Some(o) = off(r.name.lo) else { continue };
            if !offs.contains(&o) {
                continue;
            }
            let real = slip_refactor::requalify::ResolvedRefInput {
                id: r.id,
                role: r.role,
                name: r.name,
                first: r.first,
                referent: r.referent,
                found: r.found,
                enclosing: r.enclosing,
                global: r.global,
                how: r.how,
                using_directive: r.using_directive,
                found_in: r.found_in,
                using_shadow: r.using_shadow,
            };
            let stripped = slip_refactor::requalify::ResolvedRefInput {
                using_shadow: None,
                found: Some(r.referent),
                ..real
            };
            let a = fr3_decision_text(&engine.decide_resolved(&real).unwrap());
            let b = fr3_decision_text(&engine.decide_resolved(&stripped).unwrap());
            out.push(format!("{o} recorded {a}; stripped {b}"));
        }
        let table = &ast.written_refs;
        for (id, e) in table.iter() {
            let Some(o) = off(e.range.lo) else { continue };
            if e.entity.is_some() || !offs.contains(&o) {
                continue;
            }
            let Some(fs) = table.found_at_definition(id) else { continue };
            let real = slip_refactor::requalify::DependentRefInput {
                id,
                role: e.role,
                name: e.range,
                enclosing: e.enclosing,
                unresolved: false,
                builtin: false,
                found_at_def: Some(fs),
            };
            let fabricated: Vec<slip_kiln::kiln::ast::written_refs::FoundDecl> = fs
                .decls
                .iter()
                .map(|d| slip_kiln::kiln::ast::written_refs::FoundDecl {
                    decl: d.decl,
                    found: d.decl,
                })
                .collect();
            let stripped = slip_refactor::requalify::DependentRefInput {
                found_at_def: Some(slip_kiln::kiln::ast::written_refs::FoundSet {
                    decls: &fabricated,
                    how: fs.how,
                    flags: fs.flags,
                }),
                ..real
            };
            let a = fr3_decision_text(&engine.decide_dependent(&real).unwrap());
            let b = fr3_decision_text(&engine.decide_dependent(&stripped).unwrap());
            out.push(format!("{o} recorded {a}; stripped {b}"));
        }
        out.sort();
        out
    });
    let at = |needle: &str, nth: usize| src.match_indices(needle).nth(nth).unwrap().0;
    let ms = "cause Some(\"kiln/missing-shadow\")";
    let mut want = vec![
        format!("{} recorded keep; stripped keep", at("isal(1)", 0)),
        format!(
            "{} recorded keep; stripped refuse UnsupportedRole pin [legacy::f()] {ms}",
            at("isal(1)", 1)
        ),
        format!("{} recorded keep; stripped keep", at("isal(t)", 0)),
        format!(
            "{} recorded keep; stripped refuse Dependent pin [legacy::h] {ms}",
            at("isal(t)", 1)
        ),
    ];
    want.sort();
    assert_eq!(got, want);
}

const FR3_PROBES: &[Fr2Probe] = &[
    Fr2Probe {
        name: "e01-rewritten-ne-dep-gain",
        policy: "",
        files: &[
            (
                "dep/d.h",
                "#pragma once\nnamespace acme { template <class T> constexpr bool operator!=(T&&, T&&) { return true; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/d.h\"\nnamespace legacy { struct P { int v; }; constexpr bool operator==(const P& a, const P& b) { return a.v == b.v; } }\nconstexpr bool k() { return legacy::P{1} != legacy::P{1}; }\nstatic_assert(!k());\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "e02-rewritten-lt-spaceship-dep-gain",
        policy: "",
        files: &[
            (
                "dep/d.h",
                "#pragma once\nnamespace acme { template <class T> constexpr bool operator<(T&&, T&&) { return false; } }\n",
            ),
            (
                "a.cpp",
                "#include <compare>\n#include \"dep/d.h\"\nnamespace legacy { struct P { int v; }; constexpr std::strong_ordering operator<=>(const P& a, const P& b) { return a.v <=> b.v; } }\nconstexpr bool k() { return legacy::P{1} < legacy::P{2}; }\nstatic_assert(k());\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "e03-reversed-eq-dep-gain",
        policy: "",
        files: &[
            (
                "dep/d.h",
                "#pragma once\nnamespace acme { template <class A, class B> constexpr bool operator==(A&&, B&&) { return false; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/d.h\"\nnamespace legacy { struct P { int v; }; constexpr bool operator==(const P& a, int b) { return a.v == b; } }\nconstexpr bool k() { return 1 == legacy::P{1}; }\nstatic_assert(k());\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "v2d-ge-rewritten-moving-ctx",
        policy: "",
        files: &[
            (
                "dep/d.h",
                "#pragma once\n#include <compare>\nstruct G { int v; };\nconstexpr std::strong_ordering operator<=>(G a, G b) { return a.v <=> b.v; }\nnamespace acme { constexpr bool operator>=(G, G) { return false; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/d.h\"\nnamespace legacy { constexpr bool k() { return G{2} >= G{1}; } }\nstatic_assert(legacy::k());\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "v2e-ne-rewritten-moving-ctx",
        policy: "",
        files: &[
            (
                "dep/d.h",
                "#pragma once\nstruct G { int v; };\nconstexpr bool operator==(G a, G b) { return a.v == b.v; }\nnamespace acme { constexpr bool operator!=(G, G) { return false; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/d.h\"\nnamespace legacy { constexpr bool k() { return G{2} != G{1}; } }\nstatic_assert(legacy::k());\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "v2g-dependent-ne-rewritten-moving-ctx",
        policy: "",
        files: &[
            (
                "dep/d.h",
                "#pragma once\nstruct G { int v; };\nconstexpr bool operator==(G, long) { return true; }\nnamespace acme { constexpr bool operator==(G, int) { return false; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/d.h\"\nnamespace legacy { template <class T> constexpr bool k(T t) { return t != 1; } }\nstatic_assert(!legacy::k(G{1}));\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "v2h-ne-rewritten-to-eq-moving-ctx",
        policy: "",
        files: &[
            (
                "dep/d.h",
                "#pragma once\nstruct G { int v; };\nconstexpr bool operator==(G, long) { return true; }\nnamespace acme { constexpr bool operator==(G, int) { return false; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/d.h\"\nnamespace legacy { constexpr bool k() { return G{1} != 1; } }\nstatic_assert(!legacy::k());\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "v2f-plus-not-comparison-control",
        policy: "",
        files: &[
            (
                "dep/d.h",
                "#pragma once\nstruct G { int v; };\nconstexpr int operator+(G a, long) { return 1; }\nnamespace acme { struct Z {}; }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/d.h\"\nnamespace legacy { constexpr int k() { return G{2} + 1; } }\nstatic_assert(legacy::k() == 1);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "e24-op-dep-directive-in-to",
        policy: "",
        files: &[
            (
                "dep/g.h",
                "#pragma once\nstruct G { int v; };\nconstexpr bool operator==(G, long) { return true; }\n",
            ),
            (
                "dep/a.h",
                "#pragma once\n#include \"g.h\"\nnamespace other { constexpr bool operator==(G, int) { return false; } }\nnamespace acme { using namespace other; }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/g.h\"\n#include \"dep/a.h\"\nnamespace legacy { constexpr bool k() { return G{1} == 1; } }\nstatic_assert(legacy::k());\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "e25-op-dep-using-decl-in-to",
        policy: "",
        files: &[
            (
                "dep/g.h",
                "#pragma once\nstruct G { int v; };\nconstexpr bool operator==(G, long) { return true; }\n",
            ),
            (
                "dep/a.h",
                "#pragma once\n#include \"g.h\"\nnamespace other { constexpr bool operator==(G, int) { return false; } }\nnamespace acme { using other::operator==; }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/g.h\"\n#include \"dep/a.h\"\nnamespace legacy { constexpr bool k() { return G{1} == 1; } }\nstatic_assert(legacy::k());\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "e26-op-dep-inline-ns-in-to",
        policy: "",
        files: &[
            (
                "dep/g.h",
                "#pragma once\nstruct G { int v; };\nconstexpr bool operator==(G, long) { return true; }\n",
            ),
            (
                "dep/a.h",
                "#pragma once\n#include \"g.h\"\nnamespace acme { inline namespace v1 { constexpr bool operator==(G, int) { return false; } } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/g.h\"\n#include \"dep/a.h\"\nnamespace legacy { constexpr bool k() { return G{1} == 1; } }\nstatic_assert(legacy::k());\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "e27-op-dep-direct-control",
        policy: "",
        files: &[
            (
                "dep/g.h",
                "#pragma once\nstruct G { int v; };\nconstexpr bool operator==(G, long) { return true; }\n",
            ),
            (
                "dep/a.h",
                "#pragma once\n#include \"g.h\"\nnamespace acme { constexpr bool operator==(G, int) { return false; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/g.h\"\n#include \"dep/a.h\"\nnamespace legacy { constexpr bool k() { return G{1} == 1; } }\nstatic_assert(legacy::k());\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "v3d-plain-to-namespace-control",
        policy: "",
        files: &[
            (
                "dep/a.h",
                "#pragma once\nnamespace acme { constexpr int other_name(int) { return 2; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/a.h\"\nconstexpr int h(long) { return 1; }\nnamespace legacy { constexpr int m() { return h(1); } }\nstatic_assert(legacy::m() == 1);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "v3e-plus-dep-directive-in-to",
        policy: "",
        files: &[
            (
                "dep/g.h",
                "#pragma once\nstruct G { int v; };\nconstexpr int operator+(G, long) { return 1; }\n",
            ),
            (
                "dep/a.h",
                "#pragma once\n#include \"g.h\"\nnamespace other { constexpr int operator+(G, int) { return 2; } }\nnamespace acme { using namespace other; }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/g.h\"\n#include \"dep/a.h\"\nnamespace legacy { constexpr int k() { return G{1} + 1; } }\nstatic_assert(legacy::k() == 1);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "v3g-dependent-op-dep-directive-in-to",
        policy: "",
        files: &[
            (
                "dep/g.h",
                "#pragma once\nstruct G { int v; };\nconstexpr bool operator==(G, long) { return true; }\n",
            ),
            (
                "dep/a.h",
                "#pragma once\n#include \"g.h\"\nnamespace other { constexpr bool operator==(G, int) { return false; } }\nnamespace acme { using namespace other; }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/g.h\"\n#include \"dep/a.h\"\nnamespace legacy { template <class T> constexpr bool k(T t) { return t == 1; } }\nstatic_assert(legacy::k(G{1}));\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "v3h-adl-call-dep-inline-in-to",
        policy: "",
        files: &[
            (
                "dep/a.h",
                "#pragma once\nnamespace acme { inline namespace v1 { template <class T> constexpr int f(T, int) { return 2; } } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/a.h\"\nnamespace legacy { struct K {}; constexpr int f(K, long) { return 1; } }\nconstexpr int u() { return f(legacy::K{}, 1); }\nstatic_assert(u() == 1);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "e08-directive-through-moving-alias",
        policy: "stay legacy::inner::s()",
        files: &[("a.cpp", FR3_E08)],
        observers: None,
    },
    Fr2Probe {
        name: "e08c-directive-through-moving-alias-cured",
        policy: "stay legacy::inner::s()\nstay legacy::A",
        files: &[("a.cpp", FR3_E08)],
        observers: None,
    },
    Fr2Probe {
        name: "e08d-alias-own-block-stay",
        policy: "stay legacy::inner::s()\nstay legacy::A",
        files: &[(
            "a.cpp",
            "namespace other { namespace in { constexpr int y = 1; } }\nnamespace sub { namespace in { constexpr int y = 2; } }\nnamespace A = ::sub;\nnamespace legacy { namespace A = ::other; }\nnamespace legacy { constexpr int m = 0; }\nnamespace legacy { namespace inner { constexpr int s() { using namespace A::in; return y; } } }\nstatic_assert(legacy::inner::s() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "e08f-alias-mixed-block-no-use",
        policy: "stay legacy::A",
        files: &[(
            "a.cpp",
            "namespace other { namespace in { constexpr int y = 1; } }\nnamespace sub { namespace in { constexpr int y = 2; } }\nnamespace A = ::sub;\nnamespace legacy { namespace A = ::other; constexpr int m = 0; }\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "v4a-mixed-block-stayed-function",
        policy: "stay legacy::f()",
        files: &[(
            "a.cpp",
            "namespace legacy { constexpr int f() { return 1; } constexpr int m = 0; }\nstatic_assert(legacy::f() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "v4b-alias-moves-block-stays",
        policy: "stay legacy::f()",
        files: &[(
            "a.cpp",
            "namespace other { constexpr int y = 1; }\nnamespace legacy { namespace A = ::other; constexpr int f() { return 1; } }\nconstexpr int u() { return legacy::A::y + legacy::f(); }\nstatic_assert(u() == 2);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "v4c-mixed-block-stayed-class",
        policy: "stay legacy::C",
        files: &[(
            "a.cpp",
            "namespace legacy { struct C { static constexpr int v = 1; }; constexpr int m = 0; }\nconstexpr int u() { return legacy::C::v; }\nstatic_assert(u() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "v4d-alias-stay-used-unqualified-in-block",
        policy: "stay legacy::A",
        files: &[(
            "a.cpp",
            "namespace other { constexpr int y = 1; }\nnamespace sub { constexpr int y = 2; }\nnamespace A = ::sub;\nnamespace legacy { namespace A = ::other; constexpr int m = A::y; }\nstatic_assert(legacy::m == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "c1-merged-hazard-dependent-row",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace acme { namespace sub { template <class T> constexpr int w(T) { return 2; } } }\ntemplate <class T> constexpr int w(T) { return 1; }\nnamespace legacy { namespace sub { constexpr int z = 0; } }\nnamespace legacy { template <class T> constexpr int k(T t) { using namespace sub; return w(t); } }\nstatic_assert(legacy::k(0) == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "c4-pasted-operator-moving-ctx",
        policy: "",
        files: &[
            (
                "dep/a.h",
                "#pragma once\nstruct G { int v; };\nnamespace acme { constexpr int operator+=(G&, int) { return 2; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/a.h\"\nconstexpr int operator+=(G&, long) { return 1; }\n#define ADD(a, b) a +##= b\nnamespace legacy { constexpr int k() { G g{0}; return ADD(g, 1); } }\nstatic_assert(legacy::k() == 1);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "v3i-directive-merges-to-ns-with-directive",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace acme { namespace sub { namespace in2 { constexpr int w(int) { return 2; } } using namespace in2; } }\nconstexpr int w(long) { return 1; }\nnamespace legacy { namespace sub { constexpr int z = 0; } }\nnamespace legacy { constexpr int k() { using namespace sub; return w(0); } }\nstatic_assert(legacy::k() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "v3j-directive-merges-to-ns-with-inline-child",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace acme { namespace sub { inline namespace in2 { constexpr int w(int) { return 2; } } } }\nconstexpr int w(long) { return 1; }\nnamespace legacy { namespace sub { constexpr int z = 0; } }\nnamespace legacy { constexpr int k() { using namespace sub; return w(0); } }\nstatic_assert(legacy::k() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "v3k-directive-merges-plain-to-ns-control",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace acme { namespace sub { constexpr int q = 3; } }\nconstexpr int w(long) { return 1; }\nnamespace legacy { namespace sub { constexpr int z = 0; } }\nnamespace legacy { constexpr int k() { using namespace sub; return w(0); } }\nstatic_assert(legacy::k() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "v3n-directive-merges-pasted-local-use",
        policy: "",
        files: &[(
            "a.cpp",
            "#define P(a, b) a##b\nnamespace acme { namespace sub { constexpr int q = 3; } }\nnamespace legacy { namespace sub { constexpr int z = 0; } }\nnamespace legacy { constexpr int k() { using namespace sub; int lx = 1; return P(l, x) + z; } }\nstatic_assert(legacy::k() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "v4e-using-decl-stay-mixed-block-qualified-use",
        policy: "stay legacy::g",
        files: &[(
            "a.cpp",
            "namespace other { constexpr int g() { return 1; } }\nnamespace legacy { using ::other::g; constexpr int m = 0; }\nconstexpr int u() { return legacy::g(); }\nstatic_assert(u() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "v4f-using-decl-stay-mixed-block-no-use",
        policy: "stay legacy::g",
        files: &[(
            "a.cpp",
            "namespace other { constexpr int g() { return 1; } }\nnamespace legacy { using ::other::g; constexpr int m = 0; }\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "v4g-using-decl-stay-mixed-block-used-in-block",
        policy: "stay legacy::g",
        files: &[(
            "a.cpp",
            "namespace other { constexpr int g() { return 1; } }\nnamespace legacy { using ::other::g; constexpr int m = g(); }\nstatic_assert(legacy::m == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "v4h-using-decl-stay-own-block",
        policy: "stay legacy::g",
        files: &[(
            "a.cpp",
            "namespace other { constexpr int g() { return 1; } }\nnamespace legacy { using ::other::g; }\nnamespace legacy { constexpr int m = 0; }\nconstexpr int u() { return legacy::g() + legacy::m; }\nstatic_assert(u() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "v4i-alias-in-unnamed-ns-moving-block",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace other { constexpr int y = 1; }\nnamespace legacy { namespace { namespace A = ::other; } constexpr int m = A::y; }\nstatic_assert(legacy::m == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "v4j-using-in-unnamed-ns-moving-block",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace other { constexpr int g() { return 1; } }\nnamespace legacy { namespace { using ::other::g; } constexpr int m = g(); }\nstatic_assert(legacy::m == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "v8d-pasted-dependent-call-moving-template",
        policy: "",
        files: &[(
            "a.cpp",
            "#define P(a, b) a##b\ntemplate <class T> constexpr int wx(T) { return 1; }\nnamespace legacy { template <class T> constexpr int k(T t) { return P(w, x)(t); } }\nstatic_assert(legacy::k(0) == 1);\n",
        )],
        observers: None,
    },
];

const FR3_E08: &str = "namespace other { namespace in { constexpr int y = 1; } }\n\
namespace sub { namespace in { constexpr int y = 2; } }\n\
namespace A = ::sub;\n\
namespace legacy { namespace A = ::other; constexpr int m = 0; }\n\
namespace legacy { namespace inner { constexpr int s() { using namespace A::in; return y; } } }\n\
static_assert(legacy::inner::s() == 1);\n";

/// What each fix-round-3 probe gives, as [`FR2_EXPECT`].
#[allow(clippy::type_complexity)]
const FR3_EXPECT: &[(&str, &str, &[&str], &[(&str, &str)])] = &[
    (
        "e01-rewritten-ne-dep-gain",
        "refused",
        &[
            "refuse(unsupported_role) a.cpp:3:42 pin legacy::P, legacy::operator==(const legacy::P &, const legacy::P &)",
        ],
        &[],
    ),
    (
        "e02-rewritten-lt-spaceship-dep-gain",
        "refused",
        &[
            "refuse(unsupported_role) a.cpp:4:42 pin legacy::P, legacy::operator<=>(const legacy::P &, const legacy::P &)",
        ],
        &[],
    ),
    (
        "e03-reversed-eq-dep-gain",
        "refused",
        &[
            "refuse(unsupported_role) a.cpp:3:31 pin legacy::P, legacy::operator==(const legacy::P &, int)",
        ],
        &[],
    ),
    (
        "v2d-ge-rewritten-moving-ctx",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:53 pin legacy::k()"],
        &[],
    ),
    (
        "v2e-ne-rewritten-moving-ctx",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:53 pin legacy::k()"],
        &[],
    ),
    (
        "v2h-ne-rewritten-to-eq-moving-ctx",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:53 pin legacy::k()"],
        &[],
    ),
    (
        "v2g-dependent-ne-rewritten-moving-ctx",
        "refused",
        &["refuse(dependent) a.cpp:2:72 pin legacy::k"],
        &[],
    ),
    (
        "v2f-plus-not-comparison-control",
        "verified",
        &[],
        &[(
            "a.cpp",
            "#include \"dep/d.h\"\nnamespace acme { constexpr int k() { return G{2} + 1; } }\nstatic_assert(acme::k() == 1);\n",
        )],
    ),
    (
        "e24-op-dep-directive-in-to",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:53 pin legacy::k()"],
        &[],
    ),
    (
        "e25-op-dep-using-decl-in-to",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:53 pin legacy::k()"],
        &[],
    ),
    (
        "e26-op-dep-inline-ns-in-to",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:53 pin legacy::k()"],
        &[],
    ),
    (
        "e27-op-dep-direct-control",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:53 pin legacy::k()"],
        &[],
    ),
    (
        "v3d-plain-to-namespace-control",
        "verified",
        &[],
        &[(
            "a.cpp",
            "#include \"dep/a.h\"\nconstexpr int h(long) { return 1; }\nnamespace acme { constexpr int m() { return h(1); } }\nstatic_assert(acme::m() == 1);\n",
        )],
    ),
    (
        "v3e-plus-dep-directive-in-to",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:52 pin legacy::k()"],
        &[],
    ),
    (
        "v3g-dependent-op-dep-directive-in-to",
        "refused",
        &["refuse(dependent) a.cpp:3:72 pin legacy::k"],
        &[],
    ),
    (
        "v3h-adl-call-dep-inline-in-to",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:28 pin legacy::K, legacy::f(legacy::K, long)"],
        &[],
    ),
    (
        "e08-directive-through-moving-alias",
        "refused",
        &["refuse(unsupported_role) a.cpp:5:74 pin legacy::A, legacy::m"],
        &[],
    ),
    (
        "e08c-directive-through-moving-alias-cured",
        "refused",
        &["refuse(unsupported_role) a.cpp:4:34 pin legacy::m"],
        &[],
    ),
    (
        "e08d-alias-own-block-stay",
        "verified",
        &[],
        &[(
            "a.cpp",
            "namespace other { namespace in { constexpr int y = 1; } }\nnamespace sub { namespace in { constexpr int y = 2; } }\nnamespace A = ::sub;\nnamespace legacy { namespace A = ::other; }\nnamespace acme { constexpr int m = 0; }\nnamespace legacy { namespace inner { constexpr int s() { using namespace A::in; return y; } } }\nstatic_assert(legacy::inner::s() == 1);\n",
        )],
    ),
    (
        "e08f-alias-mixed-block-no-use",
        "refused",
        &["refuse(unsupported_role) a.cpp:4:34 pin legacy::m"],
        &[],
    ),
    (
        "v4d-alias-stay-used-unqualified-in-block",
        "refused",
        &["refuse(unsupported_role) a.cpp:4:34 pin legacy::m"],
        &[],
    ),
    (
        "c1-merged-hazard-dependent-row",
        "refused",
        &["refuse(unsupported_role) a.cpp:4:78 pin legacy::k"],
        &[],
    ),
    (
        "c4-pasted-operator-moving-ctx",
        "refused",
        &["refuse(unsupported_role) a.cpp:4:55 pin legacy::k()"],
        &[],
    ),
    (
        "v3i-directive-merges-to-ns-with-directive",
        "refused",
        &["refuse(unsupported_role) a.cpp:4:56 pin legacy::k()"],
        &[],
    ),
    (
        "v3j-directive-merges-to-ns-with-inline-child",
        "refused",
        &["refuse(unsupported_role) a.cpp:4:56 pin legacy::k()"],
        &[],
    ),
    (
        "v3k-directive-merges-plain-to-ns-control",
        "verified",
        &[],
        &[(
            "a.cpp",
            "namespace acme { namespace sub { constexpr int q = 3; } }\nconstexpr int w(long) { return 1; }\nnamespace acme { namespace sub { constexpr int z = 0; } }\nnamespace acme { constexpr int k() { using namespace sub; return w(0); } }\nstatic_assert(acme::k() == 1);\n",
        )],
    ),
    (
        "v3n-directive-merges-pasted-local-use",
        "refused",
        &["refuse(unsupported_role) a.cpp:4:56 pin legacy::k()"],
        &[],
    ),
    (
        "v4e-using-decl-stay-mixed-block-qualified-use",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:26 pin legacy::m"],
        &[],
    ),
    (
        "v4f-using-decl-stay-mixed-block-no-use",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:26 pin legacy::m"],
        &[],
    ),
    (
        "v4g-using-decl-stay-mixed-block-used-in-block",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:26 pin legacy::m"],
        &[],
    ),
    (
        "v4h-using-decl-stay-own-block",
        "verified",
        &[],
        &[(
            "a.cpp",
            "namespace other { constexpr int g() { return 1; } }\nnamespace legacy { using ::other::g; }\nnamespace acme { constexpr int m = 0; }\nconstexpr int u() { return legacy::g() + acme::m; }\nstatic_assert(u() == 1);\n",
        )],
    ),
    (
        "v4i-alias-in-unnamed-ns-moving-block",
        "verified",
        &[],
        &[(
            "a.cpp",
            "namespace other { constexpr int y = 1; }\nnamespace acme { namespace { namespace A = ::other; } constexpr int m = A::y; }\nstatic_assert(acme::m == 1);\n",
        )],
    ),
    (
        "v4j-using-in-unnamed-ns-moving-block",
        "verified",
        &[],
        &[(
            "a.cpp",
            "namespace other { constexpr int g() { return 1; } }\nnamespace acme { namespace { using ::other::g; } constexpr int m = g(); }\nstatic_assert(acme::m == 1);\n",
        )],
    ),
    (
        "v8d-pasted-dependent-call-moving-template",
        "refused",
        &["refuse(pasted) a.cpp:3:69 pin none"],
        &[],
    ),
];

// ---------------------------------------------------------------------------
// WP-195 fix round 4 (closing interim): the holes re-check d found turned
// into refusals (fail closed), each probe a test (`docs/wp/WP-195.md`, "Fix
// round 4"). No emulator answers more than it did: where one would be
// consulted for a shape it cannot answer, the row refuses.

/// The stays that cure `name`'s refusals (`res`, its run): its pins, and
/// then the pins each further round renders (a stayed holder whose block
/// still moves refuses in turn), up to four rounds. The cure is then checked
/// by [`fr2_cured`] (accepted, no refusal, the image compiles and runs). The
/// pins are read from the driver's lists (`CaseResult::refusal_pins`), never
/// by splitting a rendered line: its `", "` join is also inside a signature.
fn fr4_cure(name: &str, res: &CaseResult) -> String {
    let p = probe(name);
    let mut stays: BTreeSet<String> = BTreeSet::new();
    let add = |res: &CaseResult, stays: &mut BTreeSet<String>| {
        let before = stays.len();
        for pins in res.refusal_pins.values() {
            stays.extend(pins.iter().map(|p| format!("stay {p}")));
        }
        stays.len() > before
    };
    assert!(add(res, &mut stays), "{name}: no pin cures it");
    for round in 0..4 {
        let extra = stays.iter().cloned().collect::<Vec<_>>().join("\n");
        let policy = format!("{}\n{extra}", p.policy);
        let res = run_inline_case(
            &format!("{name}-cure{round}"),
            rule_of(name),
            &policy,
            p.files,
            &[],
            "verified",
            &[],
            p.observers,
        )
        .unwrap();
        if res.rendered_refusals.is_empty() || !add(&res, &mut stays) {
            break;
        }
    }
    let cure = stays.into_iter().collect::<Vec<_>>().join("\n");
    fr2_cured(name, &cure);
    cure
}

/// P1-1 (class: operator candidate sets). Kiln records a member operator as
/// found in its class (`found_in` local), so FR3's local keep took it, and a
/// non-member candidate the move brings in was never asked about: c2c
/// (`<=>`), c2h (`+`), c2i (`==` against a non-template), c2j (`<`, the
/// context moves), c2k (`-`, the class stays, the context moves) and the
/// round's own f1d (`!`), f1e (`+=`) and f1f (a member of a class outside
/// `from` whose argument's class moves) were accepted and change value
/// (`clang++-19`: the `static_assert` evaluates `2 == 1`). A member
/// operator other than `=`, `[]`, `()`, `->` or a surrogate call now takes
/// the WA-C2 path and refuses `kiln/operator-candidates` wherever the gain
/// check is consulted (WP-3849 gives the operator rows that settle it).
/// Kiln records no associated set on a member operator's row, so the check
/// is consulted whenever the TU sees `acme` (here a dependency declares
/// it), whatever stays: no pin cures it (`pin none`, `09` §11.3; staying
/// the class would not remove `acme`). Controls: f1a (`()`) and f1b (`[]`),
/// member candidates only, and f1g, f1h (no `acme` in the TU: the check is
/// not consulted) are accepted and compile.
#[test]
fn fr4_p1_1_member_operators_refuse() {
    for n in [
        "c2c-spaceship-direct-dep-template",
        "c2h-member-plus-dep-template",
        "c2i-member-eq-dep-nontemplate",
        "c2j-member-lt-ctx-moves-dep-template",
        "c2k-member-minus-stays-dep-template-ctx-moves",
        "f1d-member-not-dep-template",
        "f1e-member-plus-assign-dep-template",
        "f1f-member-of-stayer-arg-moves-dep-template",
    ] {
        let res = fr2_run(n);
        assert_cause(n, "kiln/operator-candidates");
        assert!(res.rendered_refusals.iter().all(|l| l.ends_with(" pin none")), "{n}");
    }
    for n in [
        "f1a-member-call-op-dep-template",
        "f1b-member-subscript-dep-template",
        "f1g-member-eq-fresh-to-control",
        "f1h-member-plus-fresh-to-ctx-moves-control",
    ] {
        fr2_correct(n);
    }
}

/// Carried (found by this round's variants, class P1-1): a class-type
/// operand converted to a built-in operator (`legacy::P{} + 1` through
/// `operator int()`) has no operator row from Kiln at all, so nothing can
/// refuse it. When `P` moves into a namespace that declares a better
/// `operator+` template, ADL finds it post-image (`clang++-19`: `2 == 1`).
/// Asserted as today's behaviour (accepted, the image fails its
/// `static_assert`, and `slip verify` rejects it: re-check e, N) until
/// Kiln's operator rows (WP-3849) record the expression with its associated
/// set. Design `195r` §5 row "e1d, f1c"; flipped by S6 (WP-3849 at the pin).
#[test]
fn fr4_carried_builtin_operator_has_no_row_today() {
    let n = "f1c-conversion-then-builtin-plus-dep-template";
    let res = fr2_run(n);
    let set = res.edit_set.as_ref().expect("edit set");
    assert_eq!(set.state, SetState::Accepted, "{}", res.summary());
    let pairs: Vec<(&str, &[u8])> =
        res.actual_post.iter().map(|(k, v)| (k.as_str(), v.as_slice())).collect();
    let tree = Tree::new(&common::work_root(), "fr4-f1c-post", &pairs).unwrap();
    let out = Command::new("clang++-19")
        .args(["-std=c++20", "-fsyntax-only", "-I"])
        .arg(tree.root())
        .arg("-I")
        .arg(tree.root().join("dep"))
        .arg(tree.root().join("a.cpp"))
        .output()
        .expect("clang++-19");
    assert!(!out.status.success(), "f1c: WP-3849 landed? flip this test");
    s1_verify_rejects(&res, "static assertion failed due to requirement 'k() == 1'");
}

/// P1-3 (class: the gain checks never look above `to`). Under `legacy =>
/// outer::acme` the moved code also finds names in `outer`, which no check
/// asks about: mt-c2f (`+`) and mt-c2g (`==`) were accepted and pick
/// `outer`'s operator (`clang++-19`: the value changes), as do the round's
/// mt-v2a (a ud-suffix), mt-v2b (a dependent `<`) and mt-v2c (a unary `-`).
/// Every row whose verdict consults `operator_gain_consulted` or
/// `to_namespaces_declare` refuses `kiln/namespace-lookup` when `to` has
/// more than one component (the checks are not extended upward). mt-v2d
/// (`outer` declares nothing) refuses too: the cost of failing closed.
#[test]
fn fr4_p1_3_multi_part_to_refuses_namespace_lookup() {
    for n in [
        "mt-c2f-plus-parent-of-to-hides-global",
        "mt-c2g-eq-parent-of-to-hides-global",
        "mt-v2a-udsuffix-parent-of-to-hides-global",
        "mt-v2c-unary-minus-parent-of-to-hides-global",
        "mt-v2d-plus-no-outer-decl-control",
    ] {
        let res = fr2_run(n);
        assert_cause(n, "kiln/namespace-lookup");
        fr4_cure(n, &res);
    }
    fr2_run("mt-v2b-dependent-lt-parent-of-to-hides-global");
    assert_cause("mt-v2b-dependent-lt-parent-of-to-hides-global", "kiln/namespace-lookup");
}

/// P1-2 (class: the block read through the semantic context). Kiln's
/// `ctx()` of a declaration in a reopened namespace is the namespace's
/// first opening, possibly in another file; the block is the opening that
/// holds it (`decls.lexical_ctx`). w12 (`using ::wait4;` in a second, all
/// mover opening; the first, in `s.h`, all stayers) was refused
/// `stay_not_honoured` (an over-refusal, LLVM's `Program.inc`) and is now
/// accepted. w13 (a stayed using-declaration) and w14 (a stayed alias) in a
/// mixed second opening, the first all stayers, were accepted and renamed
/// with their block (`clang++-19`: no member named `wait4` / `A` in
/// `legacy::sys`); they refuse `stay_not_honoured`, pinning the block's
/// movers. The round's w16 (a third, nested opening) refuses likewise; w15
/// and w17 (a stayer alone in its opening, the first moving) are accepted.
#[test]
fn fr4_p1_2_block_identity_is_lexical() {
    for n in [
        "w12-using-in-second-opening-first-opening-stays",
        "w15-alias-stay-alone-in-second-opening-first-all-move",
        "w17-var-stay-alone-in-second-opening-first-moves",
    ] {
        fr2_correct(n);
    }
    for n in [
        "w13-using-stay-in-mixed-second-opening-first-all-stay",
        "w14-alias-stay-in-mixed-second-opening-first-all-stay",
        "w16-using-stay-nested-third-opening-mixed",
    ] {
        let res = fr2_run(n);
        assert_cause(n, "stay_not_honoured");
        fr4_cure(n, &res);
    }
}

/// N-D2 guard (ledger row 96): until WP-194's wraps have a CLI caller, a
/// stay on a unit in a block that moves is never honoured (the block is
/// renamed whole). s1 (a nested variable) and s2 (a variable) were accepted
/// and their images do not compile; s3 compiles and silently picks a
/// dependency's `legacy::f(long)` over the stayed `legacy::f(int)` (value 2,
/// not 1). Every row naming such a stayer, or written inside one, refuses
/// `stay_not_honoured`, pinning the block's movers; staying them converges.
/// The round's s4 (a stayed class's member) and s5 (a dependent call
/// finding the stayer) refuse likewise.
#[test]
fn fr4_nd2_stays_in_a_moving_block_refuse() {
    for n in [
        "s1-stay-nested-var-in-mixed-block",
        "s2-stay-var-in-mixed-block",
        "s3-nd2-stayer-moves-dep-overload-in-old-root",
        "s4-stayed-class-member-in-mixed-block",
        "s5-stayed-function-dependent-use-in-mixed-block",
    ] {
        let res = fr2_run(n);
        assert_cause(n, "stay_not_honoured");
        assert_eq!(fr4_cure(n, &res), "stay legacy::m", "{n}");
    }
}

/// Carried (the round's variant s6): a stayer no row names or is written in
/// has no row to refuse, so the N-D2 guard cannot see it; the block is
/// renamed and the stay silently dropped (`acme::y`). Verify rejects the
/// image (its declared `kept` line names `legacy::y`; asserted since
/// re-check e, N). Asserted as today's behaviour until S2 (H at the fold: a
/// block refusal whose cure converges; design `195r` §5 row "P1-a (w-e1,
/// w-e4, n-e9, n-e10), s6, w-e5").
#[test]
fn fr4_carried_nd2_unreferenced_stayer_today() {
    let res = fr2_run("s6-stayed-var-unreferenced-in-mixed-block");
    let post = String::from_utf8_lossy(&res.actual_post["a.cpp"]).into_owned();
    assert!(post.starts_with("namespace acme { constexpr int y = 1;"), "{post}");
    s1_verify_rejects(&res, "no unit of the post-images is named `[variable] legacy::y`");
}

/// M4-R4 narrow guard: a directive's or alias's target `p` under `from`
/// that the spelling still names (or now names relative to a moving
/// holder) but that no staying part keeps declared would dangle post-image.
/// v4k (an alias in a mixed block, its relative target stays), v4l (the
/// same in its own block), v4m (a directive in a moving function, its
/// relative target stays) and v4n, v4q, v4r, v4s, v4t (untouched aliases
/// and directives naming a namespace that moves away) were accepted and do
/// not compile (`clang++-19`: no namespace named `x` / `legacy`); the
/// round's v4u (`using namespace legacy;` at global scope) likewise. They
/// refuse `dangling_target`, pinning a block that keeps the target, or the
/// holder; the pins cure. Controls: v4v (the dependency keeps `legacy::x`
/// declared: a two-view namespace), v4w and v4x (the target moves with the
/// holder) are accepted and compile.
#[test]
fn fr4_m4r4_dangling_targets_refuse() {
    for n in [
        "v4k-alias-relative-target-stays-mixed-block",
        "v4l-alias-relative-target-stays-own-block",
        "v4m-moving-directive-relative-target-stays",
        "v4n-untouched-alias-to-moving-ns",
        "v4q-untouched-directive-to-moving-ns",
        "v4r-untouched-alias-to-moving-ns-global-qual",
        "v4s-untouched-alias-to-moving-root",
        "v4t-moving-alias-global-target-moves",
        "v4u-untouched-directive-to-moving-root",
    ] {
        let res = fr2_run(n);
        assert_cause(n, "dangling_target");
        fr4_cure(n, &res);
    }
    for n in [
        "v4v-untouched-alias-to-two-view-ns-control",
        "v4w-moving-directive-relative-target-moves-control",
        "v4x-moving-alias-relative-target-moves-control",
    ] {
        fr2_correct(n);
    }
}

/// D4 (re-check d's surviving mutant): WA-C1 respells a captured target
/// from the root only when it is not under `from`. c1h's
/// `using namespace legacy::sub;` in staying `other`, `legacy` reported
/// captured: `::legacy::sub` would dangle once `legacy::sub` moves, so the
/// target refuses `captured_target` (pin none: no stay cures capture),
/// while `y` is respelled `acme::sub::y`.
#[test]
fn fr4_c1h_captured_target_under_from_is_not_respelled_from_the_root() {
    let src = "namespace legacy { namespace sub { constexpr int y = 1; } }\n\
               namespace other { using namespace legacy::sub; constexpr int g() { return y; } }\n\
               static_assert(other::g() == 1);\n";
    let edits = r5_run("fr4-c1h", &[("a.cpp", src)], b"legacy");
    assert_eq!(replaced_spelled_texts(&edits), ["acme::sub::y"]);
    let target = u64::try_from(src.find("legacy::sub;").unwrap()).unwrap();
    let refused: Vec<_> = edits
        .claims
        .iter()
        .filter(|c| c.stance == slip_model::edits::Stance::Refuse)
        .map(|c| (c.lo, c.hi, c.reason, c.notes.clone()))
        .collect();
    assert_eq!(
        refused,
        [(
            target,
            target + 11,
            slip_model::edits::Reason::UnsupportedRole,
            vec![b"captured_target".to_vec()]
        )]
    );
}

/// P3-2, a Kiln defect (sent to kiln-helper): the `SpecTarget` row of an
/// explicit specialisation outside the main file (`template <> struct
/// fp<int>` in `fp.h`) carries an inverted span, so it has no editable
/// range and refuses `crossing`, pinning the template and the
/// specialisation. This pins today's refusal.
///
/// After Kiln's fix the row is editable and the image is accepted:
/// `("q3a-explicit-spec-in-header", "verified", &[], &[])`, with `fp.h`
/// renamed to `namespace acme { ... }` and `a.cpp`'s use respelled
/// `acme::fp<int>::v`.
#[test]
fn fr4_q3a_spec_target_outside_the_main_file_refuses_crossing() {
    fr2_run("q3a-explicit-spec-in-header");
}

const FR4_PROBES: &[Fr2Probe] = &[
    Fr2Probe {
        name: "c2c-spaceship-direct-dep-template",
        policy: "",
        files: &[
            (
                "dep/d.h",
                "#pragma once\nnamespace acme { template <class T> constexpr int operator<=>(T&, T&) { return 2; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/d.h\"\nnamespace legacy { struct P { constexpr int operator<=>(const P&) const { return 1; } }; }\nconstexpr int k() { legacy::P a{}, b{}; return a <=> b; }\nstatic_assert(k() == 1);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "c2h-member-plus-dep-template",
        policy: "",
        files: &[
            (
                "dep/d.h",
                "#pragma once\nnamespace acme { template <class T> constexpr int operator+(T&, T&) { return 2; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/d.h\"\nnamespace legacy { struct P { constexpr int operator+(const P&) const { return 1; } }; }\nconstexpr int k() { legacy::P a{}, b{}; return a + b; }\nstatic_assert(k() == 1);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "c2i-member-eq-dep-nontemplate",
        policy: "",
        files: &[
            (
                "dep/d.h",
                "#pragma once\nnamespace acme { template <class T> constexpr bool operator==(T&, int) { return false; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/d.h\"\nnamespace legacy { struct P { constexpr bool operator==(int) const { return true; } }; }\nconstexpr bool k() { legacy::P a{}; return a == 0; }\nstatic_assert(k());\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "c2j-member-lt-ctx-moves-dep-template",
        policy: "",
        files: &[
            (
                "dep/d.h",
                "#pragma once\nnamespace acme { template <class T> constexpr bool operator<(T&, T&) { return false; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/d.h\"\nnamespace legacy { struct P { constexpr bool operator<(const P&) const { return true; } }; constexpr bool k() { P a{}, b{}; return a < b; } }\nstatic_assert(legacy::k());\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "c2k-member-minus-stays-dep-template-ctx-moves",
        policy: "stay legacy::P\n",
        files: &[
            (
                "dep/d.h",
                "#pragma once\nnamespace acme { template <class T> constexpr int operator-(T&, T&) { return 2; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/d.h\"\nnamespace legacy { struct P { constexpr int operator-(const P&) const { return 1; } }; }\nnamespace legacy { constexpr int k() { P a{}, b{}; return a - b; } }\nstatic_assert(legacy::k() == 1);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "mt-c2f-plus-parent-of-to-hides-global",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace other { struct X {}; }\nnamespace outer { constexpr int operator+(other::X, long) { return 2; } }\nconstexpr int operator+(other::X, int) { return 1; }\nnamespace legacy { constexpr int k() { return other::X{} + 0; } }\nstatic_assert(legacy::k() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "mt-c2g-eq-parent-of-to-hides-global",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace other { struct X {}; }\nnamespace outer { constexpr bool operator==(other::X, long) { return false; } }\nconstexpr bool operator==(other::X, int) { return true; }\nnamespace legacy { constexpr bool k() { return other::X{} == 0; } }\nstatic_assert(legacy::k());\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "w12-using-in-second-opening-first-opening-stays",
        policy: "stay legacy::sys::a\n",
        files: &[
            ("dep/d.h", "#pragma once\nextern \"C\" int wait4(int);\n"),
            ("s.h", "#pragma once\nnamespace legacy { namespace sys { constexpr int a = 1; } }\n"),
            (
                "a.cpp",
                "#include \"dep/d.h\"\n#include \"s.h\"\nnamespace legacy { namespace sys {\nusing ::wait4;\n} }\nint q() { return legacy::sys::wait4(1) + legacy::sys::a; }\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "w13-using-stay-in-mixed-second-opening-first-all-stay",
        policy: "stay legacy::sys::a\nstay legacy::sys::wait4\n",
        files: &[
            ("dep/d.h", "#pragma once\nextern \"C\" int wait4(int);\n"),
            ("s.h", "#pragma once\nnamespace legacy { namespace sys { constexpr int a = 1; } }\n"),
            (
                "a.cpp",
                "#include \"dep/d.h\"\n#include \"s.h\"\nnamespace legacy { namespace sys {\nusing ::wait4;\nconstexpr int b = 2;\n} }\nint q() { return legacy::sys::wait4(1) + legacy::sys::a + legacy::sys::b; }\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "w14-alias-stay-in-mixed-second-opening-first-all-stay",
        policy: "stay legacy::sys::a\nstay legacy::sys::A\n",
        files: &[
            (
                "s.h",
                "#pragma once\nnamespace other { constexpr int y = 1; }\nnamespace legacy { namespace sys { constexpr int a = 1; } }\n",
            ),
            (
                "a.cpp",
                "#include \"s.h\"\nnamespace legacy { namespace sys {\nnamespace A = ::other;\nconstexpr int b = 2;\n} }\nconstexpr int q() { return legacy::sys::A::y + legacy::sys::a + legacy::sys::b; }\nstatic_assert(q() == 4);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "s1-stay-nested-var-in-mixed-block",
        policy: "stay legacy::x::y\n",
        files: &[(
            "a.cpp",
            "namespace legacy { namespace x { constexpr int y = 1; } constexpr int m = 0; }\nconstexpr int u() { return legacy::x::y + legacy::m; }\nstatic_assert(u() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "s2-stay-var-in-mixed-block",
        policy: "stay legacy::y\n",
        files: &[(
            "a.cpp",
            "namespace legacy { constexpr int y = 1; constexpr int m = 0; }\nconstexpr int u() { return legacy::y + legacy::m; }\nstatic_assert(u() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "s3-nd2-stayer-moves-dep-overload-in-old-root",
        policy: "stay legacy::f(int)\n",
        files: &[
            ("dep/d.h", "#pragma once\nnamespace legacy { constexpr int f(long) { return 2; } }\n"),
            (
                "a.cpp",
                "#include \"dep/d.h\"\nnamespace legacy { constexpr int f(int) { return 1; } constexpr int m = 0; }\nconstexpr int r = legacy::f(1) + legacy::m;\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "v4k-alias-relative-target-stays-mixed-block",
        policy: "stay legacy::x::y\n",
        files: &[(
            "a.cpp",
            "namespace legacy { namespace x { constexpr int y = 1; } }\nnamespace legacy { namespace A = x; constexpr int m = 0; }\nconstexpr int u() { return legacy::A::y + legacy::m; }\nstatic_assert(u() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "v4l-alias-relative-target-stays-own-block",
        policy: "stay legacy::x::y\n",
        files: &[(
            "a.cpp",
            "namespace legacy { namespace x { constexpr int y = 1; } }\nnamespace legacy { namespace A = x; }\nnamespace legacy { constexpr int m = 0; }\nconstexpr int u() { return legacy::A::y + legacy::m; }\nstatic_assert(u() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "v4m-moving-directive-relative-target-stays",
        policy: "stay legacy::x::y\n",
        files: &[(
            "a.cpp",
            "namespace legacy { namespace x { constexpr int y = 1; } }\nnamespace legacy { constexpr int k() { using namespace x; return y; } }\nstatic_assert(legacy::k() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "v4n-untouched-alias-to-moving-ns",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace legacy { namespace x { constexpr int y = 1; } }\nnamespace A = legacy::x;\nconstexpr int u() { return A::y; }\nstatic_assert(u() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "v4q-untouched-directive-to-moving-ns",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace legacy { namespace x { constexpr int y = 1; } }\nusing namespace legacy::x;\nconstexpr int u() { return y; }\nstatic_assert(u() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "v4r-untouched-alias-to-moving-ns-global-qual",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace legacy { namespace x { constexpr int y = 1; } }\nnamespace A = ::legacy::x;\nconstexpr int u() { return A::y; }\nstatic_assert(u() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "v4s-untouched-alias-to-moving-root",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace legacy { constexpr int y = 1; }\nnamespace A = legacy;\nconstexpr int u() { return A::y; }\nstatic_assert(u() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "v4t-moving-alias-global-target-moves",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace legacy { namespace x { constexpr int y = 1; } }\nnamespace legacy { namespace A = ::legacy::x; constexpr int m = A::y; }\nstatic_assert(legacy::m == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "q3a-explicit-spec-in-header",
        policy: "",
        files: &[
            (
                "fp.h",
                "#pragma once\nnamespace legacy { template <class T> struct fp { static constexpr int v = 0; };\ntemplate <> struct fp<int> { static constexpr int v = 1; }; }\n",
            ),
            ("a.cpp", "#include \"fp.h\"\nstatic_assert(legacy::fp<int>::v == 1);\n"),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "f1a-member-call-op-dep-template",
        policy: "",
        files: &[
            (
                "dep/d.h",
                "#pragma once\nnamespace acme { template <class T> constexpr int operator+(T&, int) { return 2; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/d.h\"\nnamespace legacy { struct P { constexpr int operator()(int) const { return 1; } }; }\nconstexpr int k() { legacy::P a{}; return a(0); }\nstatic_assert(k() == 1);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "f1b-member-subscript-dep-template",
        policy: "",
        files: &[
            (
                "dep/d.h",
                "#pragma once\nnamespace acme { template <class T> constexpr int operator+(T&, int) { return 2; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/d.h\"\nnamespace legacy { struct P { constexpr int operator[](int) const { return 1; } }; }\nconstexpr int k() { legacy::P a{}; return a[0]; }\nstatic_assert(k() == 1);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "f1c-conversion-then-builtin-plus-dep-template",
        policy: "",
        files: &[
            (
                "dep/d.h",
                "#pragma once\nnamespace acme { template <class T> constexpr int operator+(const T&, int) { return 2; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/d.h\"\nnamespace legacy { struct P { constexpr operator int() const { return 0; } }; }\nconstexpr int k() { return legacy::P{} + 1; }\nstatic_assert(k() == 1);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "f1d-member-not-dep-template",
        policy: "",
        files: &[
            (
                "dep/d.h",
                "#pragma once\nnamespace acme { template <class T> constexpr int operator!(T&) { return 2; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/d.h\"\nnamespace legacy { struct P { constexpr int operator!() const { return 1; } }; }\nconstexpr int k() { legacy::P a{}; return !a; }\nstatic_assert(k() == 1);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "f1e-member-plus-assign-dep-template",
        policy: "",
        files: &[
            (
                "dep/d.h",
                "#pragma once\nnamespace acme { template <class T> constexpr int operator+=(T&, int) { return 2; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/d.h\"\nnamespace legacy { struct P { constexpr int operator+=(long) { return 1; } }; }\nconstexpr int k() { legacy::P a{}; return a += 0; }\nstatic_assert(k() == 1);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "f1f-member-of-stayer-arg-moves-dep-template",
        policy: "",
        files: &[
            (
                "dep/d.h",
                "#pragma once\nnamespace acme { template <class T, class U> constexpr int operator-(T&, U) { return 2; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/d.h\"\nnamespace legacy { struct R {}; }\nstruct Q { constexpr int operator-(const legacy::R&) const { return 1; } };\nconstexpr int k() { Q q{}; return q - legacy::R{}; }\nstatic_assert(k() == 1);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "f1g-member-eq-fresh-to-control",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace legacy { struct P { constexpr bool operator==(int) const { return true; } }; }\nconstexpr bool k() { legacy::P a{}; return a == 0; }\nstatic_assert(k());\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "f1h-member-plus-fresh-to-ctx-moves-control",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace legacy { struct P { constexpr int operator+(int) const { return 1; } }; constexpr int k() { P a{}; return a + 0; } }\nstatic_assert(legacy::k() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "mt-v2a-udsuffix-parent-of-to-hides-global",
        policy: "",
        files: &[(
            "a.cpp",
            "constexpr int operator\"\"_k(unsigned long long) { return 1; }\nnamespace outer { constexpr int operator\"\"_k(unsigned long long) { return 2; } }\nnamespace legacy { constexpr int k() { return 0_k; } }\nstatic_assert(legacy::k() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "mt-v2b-dependent-lt-parent-of-to-hides-global",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace other { struct X {}; }\nnamespace outer { constexpr bool operator<(other::X, long) { return false; } }\nconstexpr bool operator<(other::X, int) { return true; }\nnamespace legacy { template <class T> constexpr bool k(T t) { return t < 0; } }\nstatic_assert(legacy::k(other::X{}));\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "mt-v2c-unary-minus-parent-of-to-hides-global",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace other { struct X {}; }\nnamespace outer { constexpr int operator-(other::X) { return 2; } }\nconstexpr int operator-(other::X) { return 1; }\nnamespace legacy { constexpr int k() { return -other::X{}; } }\nstatic_assert(legacy::k() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "mt-v2d-plus-no-outer-decl-control",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace other { struct X {}; }\nconstexpr int operator+(other::X, int) { return 1; }\nnamespace legacy { constexpr int k() { return other::X{} + 0; } }\nstatic_assert(legacy::k() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "w15-alias-stay-alone-in-second-opening-first-all-move",
        policy: "stay legacy::sys::A\n",
        files: &[
            (
                "s.h",
                "#pragma once\nnamespace other { constexpr int y = 1; }\nnamespace legacy { namespace sys { constexpr int a = 1; } }\n",
            ),
            (
                "a.cpp",
                "#include \"s.h\"\nnamespace legacy { namespace sys {\nnamespace A = ::other;\n} }\nconstexpr int q() { return legacy::sys::A::y + legacy::sys::a; }\nstatic_assert(q() == 2);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "w16-using-stay-nested-third-opening-mixed",
        policy: "stay legacy::sys::in::g\n",
        files: &[
            (
                "s.h",
                "#pragma once\nconstexpr int g() { return 1; }\nnamespace legacy { namespace sys { namespace in { constexpr int a = 1; } } }\n",
            ),
            (
                "a.cpp",
                "#include \"s.h\"\nnamespace legacy { namespace sys { namespace in {\nusing ::g;\nconstexpr int b = 2;\n} } }\nconstexpr int q() { return legacy::sys::in::g() + legacy::sys::in::a + legacy::sys::in::b; }\nstatic_assert(q() == 4);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "w17-var-stay-alone-in-second-opening-first-moves",
        policy: "stay legacy::sys::b\n",
        files: &[
            ("s.h", "#pragma once\nnamespace legacy { namespace sys { constexpr int a = 1; } }\n"),
            (
                "a.cpp",
                "#include \"s.h\"\nnamespace legacy { namespace sys {\nconstexpr int b = 2;\n} }\nconstexpr int q() { return legacy::sys::a + legacy::sys::b; }\nstatic_assert(q() == 3);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "s4-stayed-class-member-in-mixed-block",
        policy: "stay legacy::C\n",
        files: &[(
            "a.cpp",
            "namespace legacy { struct C { static constexpr int v = 1; }; constexpr int m = 0; }\nconstexpr int u() { return legacy::C::v + legacy::m; }\nstatic_assert(u() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "s5-stayed-function-dependent-use-in-mixed-block",
        policy: "stay legacy::f(int)\n",
        files: &[
            ("dep/d.h", "#pragma once\nnamespace legacy { constexpr int f(long) { return 2; } }\n"),
            (
                "a.cpp",
                "#include \"dep/d.h\"\nnamespace legacy { constexpr int f(int) { return 1; } constexpr int m = 0; }\ntemplate <class T> constexpr int r(T t) { return legacy::f(t); }\nstatic_assert(r(1) == 1);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "s6-stayed-var-unreferenced-in-mixed-block",
        policy: "stay legacy::y\n",
        files: &[(
            "a.cpp",
            "namespace legacy { constexpr int y = 1; constexpr int m = 0; }\nconstexpr int u() { return legacy::m; }\nstatic_assert(u() == 0);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "v4u-untouched-directive-to-moving-root",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace legacy { constexpr int y = 1; }\nusing namespace legacy;\nconstexpr int u() { return y; }\nstatic_assert(u() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "v4v-untouched-alias-to-two-view-ns-control",
        policy: "",
        files: &[
            (
                "dep/d.h",
                "#pragma once\nnamespace legacy { namespace x { constexpr int z = 2; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/d.h\"\nnamespace legacy { namespace x { constexpr int y = 1; } }\nnamespace A = legacy::x;\nconstexpr int u() { return A::z; }\nstatic_assert(u() == 2);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "v4w-moving-directive-relative-target-moves-control",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace legacy { namespace x { constexpr int y = 1; } }\nnamespace legacy { constexpr int k() { using namespace x; return y; } }\nstatic_assert(legacy::k() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "v4x-moving-alias-relative-target-moves-control",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace legacy { namespace x { constexpr int y = 1; } }\nnamespace legacy { namespace A = x; constexpr int m = A::y; }\nstatic_assert(legacy::m == 1);\n",
        )],
        observers: None,
    },
];

#[allow(clippy::type_complexity)]
const FR4_EXPECT: &[(&str, &str, &[&str], &[(&str, &str)])] = &[
    (
        "c2c-spaceship-direct-dep-template",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:50 pin none"],
        &[],
    ),
    (
        "c2h-member-plus-dep-template",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:50 pin none"],
        &[],
    ),
    (
        "c2i-member-eq-dep-nontemplate",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:46 pin none"],
        &[],
    ),
    (
        "c2j-member-lt-ctx-moves-dep-template",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:134 pin none"],
        &[],
    ),
    (
        "c2k-member-minus-stays-dep-template-ctx-moves",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:61 pin none"],
        &[],
    ),
    (
        "mt-c2f-plus-parent-of-to-hides-global",
        "refused",
        &["refuse(unsupported_role) a.cpp:4:58 pin legacy::k()"],
        &[],
    ),
    (
        "mt-c2g-eq-parent-of-to-hides-global",
        "refused",
        &["refuse(unsupported_role) a.cpp:4:59 pin legacy::k()"],
        &[],
    ),
    (
        "w12-using-in-second-opening-first-opening-stays",
        "verified",
        &[],
        &[
            (
                "a.cpp",
                r#"#include "dep/d.h"
#include "s.h"
namespace acme { namespace sys {
using ::wait4;
} }
int q() { return acme::sys::wait4(1) + legacy::sys::a; }
"#,
            ),
            (
                "s.h",
                r"#pragma once
namespace legacy { namespace sys { constexpr int a = 1; } }
",
            ),
        ],
    ),
    (
        "w13-using-stay-in-mixed-second-opening-first-all-stay",
        "refused",
        &["refuse(unsupported_role) a.cpp:4:7 pin legacy::sys::b"],
        &[],
    ),
    (
        "w14-alias-stay-in-mixed-second-opening-first-all-stay",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:15 pin legacy::sys::b"],
        &[],
    ),
    (
        "s1-stay-nested-var-in-mixed-block",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:28 pin legacy::m"],
        &[],
    ),
    (
        "s2-stay-var-in-mixed-block",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:28 pin legacy::m"],
        &[],
    ),
    (
        "s3-nd2-stayer-moves-dep-overload-in-old-root",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:19 pin legacy::m"],
        &[],
    ),
    (
        "v4k-alias-relative-target-stays-mixed-block",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:34 pin legacy::A"],
        &[],
    ),
    (
        "v4l-alias-relative-target-stays-own-block",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:34 pin legacy::A"],
        &[],
    ),
    (
        "v4m-moving-directive-relative-target-stays",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:56 pin legacy::k()"],
        &[],
    ),
    (
        "v4n-untouched-alias-to-moving-ns",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:15 pin legacy::x::y"],
        &[],
    ),
    (
        "v4q-untouched-directive-to-moving-ns",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:17 pin legacy::x::y"],
        &[],
    ),
    (
        "v4r-untouched-alias-to-moving-ns-global-qual",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:15 pin legacy::x::y"],
        &[],
    ),
    (
        "v4s-untouched-alias-to-moving-root",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:15 pin legacy::y"],
        &[],
    ),
    (
        "v4t-moving-alias-global-target-moves",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:34 pin legacy::x::y"],
        &[],
    ),
    (
        "q3a-explicit-spec-in-header",
        "refused",
        &["refuse(crossing) fp.h:3:20 pin legacy::fp, legacy::fp<int>"],
        &[],
    ),
    (
        "f1a-member-call-op-dep-template",
        "verified",
        &[],
        &[(
            "a.cpp",
            r#"#include "dep/d.h"
namespace acme { struct P { constexpr int operator()(int) const { return 1; } }; }
constexpr int k() { acme::P a{}; return a(0); }
static_assert(k() == 1);
"#,
        )],
    ),
    (
        "f1b-member-subscript-dep-template",
        "verified",
        &[],
        &[(
            "a.cpp",
            r#"#include "dep/d.h"
namespace acme { struct P { constexpr int operator[](int) const { return 1; } }; }
constexpr int k() { acme::P a{}; return a[0]; }
static_assert(k() == 1);
"#,
        )],
    ),
    (
        "f1c-conversion-then-builtin-plus-dep-template",
        "verified",
        &[],
        &[(
            "a.cpp",
            r#"#include "dep/d.h"
namespace acme { struct P { constexpr operator int() const { return 0; } }; }
constexpr int k() { return acme::P{} + 1; }
static_assert(k() == 1);
"#,
        )],
    ),
    (
        "f1d-member-not-dep-template",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:43 pin none"],
        &[],
    ),
    (
        "f1e-member-plus-assign-dep-template",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:45 pin none"],
        &[],
    ),
    (
        "f1f-member-of-stayer-arg-moves-dep-template",
        "refused",
        &["refuse(unsupported_role) a.cpp:4:37 pin none"],
        &[],
    ),
    (
        "f1g-member-eq-fresh-to-control",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"namespace acme { struct P { constexpr bool operator==(int) const { return true; } }; }
constexpr bool k() { acme::P a{}; return a == 0; }
static_assert(k());
",
        )],
    ),
    (
        "f1h-member-plus-fresh-to-ctx-moves-control",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"namespace acme { struct P { constexpr int operator+(int) const { return 1; } }; constexpr int k() { P a{}; return a + 0; } }
static_assert(acme::k() == 1);
",
        )],
    ),
    (
        "mt-v2a-udsuffix-parent-of-to-hides-global",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:48 pin legacy::k()"],
        &[],
    ),
    (
        "mt-v2b-dependent-lt-parent-of-to-hides-global",
        "refused",
        &["refuse(dependent) a.cpp:4:72 pin legacy::k"],
        &[],
    ),
    (
        "mt-v2c-unary-minus-parent-of-to-hides-global",
        "refused",
        &["refuse(unsupported_role) a.cpp:4:47 pin legacy::k()"],
        &[],
    ),
    (
        "mt-v2d-plus-no-outer-decl-control",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:58 pin legacy::k()"],
        &[],
    ),
    (
        "w15-alias-stay-alone-in-second-opening-first-all-move",
        "verified",
        &[],
        &[
            (
                "a.cpp",
                r#"#include "s.h"
namespace legacy { namespace sys {
namespace A = ::other;
} }
constexpr int q() { return legacy::sys::A::y + acme::sys::a; }
static_assert(q() == 2);
"#,
            ),
            (
                "s.h",
                r"#pragma once
namespace other { constexpr int y = 1; }
namespace acme { namespace sys { constexpr int a = 1; } }
",
            ),
        ],
    ),
    (
        "w16-using-stay-nested-third-opening-mixed",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:7 pin legacy::sys::in::b"],
        &[],
    ),
    (
        "w17-var-stay-alone-in-second-opening-first-moves",
        "verified",
        &[],
        &[
            (
                "a.cpp",
                r#"#include "s.h"
namespace legacy { namespace sys {
constexpr int b = 2;
} }
constexpr int q() { return acme::sys::a + legacy::sys::b; }
static_assert(q() == 3);
"#,
            ),
            (
                "s.h",
                r"#pragma once
namespace acme { namespace sys { constexpr int a = 1; } }
",
            ),
        ],
    ),
    (
        "s4-stayed-class-member-in-mixed-block",
        "refused",
        &[
            "refuse(unsupported_role) a.cpp:2:28 pin legacy::m",
            "refuse(unsupported_role) a.cpp:2:39 pin legacy::m",
        ],
        &[],
    ),
    (
        "s5-stayed-function-dependent-use-in-mixed-block",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:50 pin legacy::m"],
        &[],
    ),
    (
        "s6-stayed-var-unreferenced-in-mixed-block",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"namespace acme { constexpr int y = 1; constexpr int m = 0; }
constexpr int u() { return acme::m; }
static_assert(u() == 0);
",
        )],
    ),
    (
        "v4u-untouched-directive-to-moving-root",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:17 pin legacy::y"],
        &[],
    ),
    (
        "v4v-untouched-alias-to-two-view-ns-control",
        "verified",
        &[],
        &[(
            "a.cpp",
            r#"#include "dep/d.h"
namespace acme { namespace x { constexpr int y = 1; } }
namespace A = legacy::x;
constexpr int u() { return A::z; }
static_assert(u() == 2);
"#,
        )],
    ),
    (
        "v4w-moving-directive-relative-target-moves-control",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"namespace acme { namespace x { constexpr int y = 1; } }
namespace acme { constexpr int k() { using namespace x; return acme::x::y; } }
static_assert(acme::k() == 1);
",
        )],
    ),
    (
        "v4x-moving-alias-relative-target-moves-control",
        "verified",
        &[],
        &[(
            "a.cpp",
            r"namespace acme { namespace x { constexpr int y = 1; } }
namespace acme { namespace A = x; constexpr int m = acme::x::y; }
static_assert(acme::m == 1);
",
        )],
    ),
];

// ---------------------------------------------------------------------------
// WP-195 S1 (re-check e, the design revisit's interim): every re-check e
// finding as a carried test (`docs/wp/WP-195.md`, "Re-check e and the design
// revisit"; design `docs/design/notes/195r-requalify-on-kiln.md`, §1 and §5).
// Each pins today's output and, for an accepted image, what `slip verify`
// says of it (`tests/common/verify_cli.rs`). Nothing here changes the engine:
// the package named in each test's comment flips it. Standing rule: no round
// extends a function of the design's §1 emulation lists.

/// What `slip verify` says of `res`'s image: the pre- and post-image trees,
/// every main file outside `dep/` an observer, the declared text the rule's
/// `relocate` line plus a `kept` line per stayer of the fold
/// (`CaseResult::kept_keys`).
fn s1_verify(res: &CaseResult) -> (common::verify_cli::Outcome, std::path::PathBuf) {
    let rule = rule_of(&res.case);
    let pre_refs: Vec<(&str, &[u8])> =
        res.pre_files.iter().map(|(k, v)| (k.as_str(), v.as_slice())).collect();
    let post_refs: Vec<(&str, &[u8])> =
        res.actual_post.iter().map(|(k, v)| (k.as_str(), v.as_slice())).collect();
    let root = common::work_root();
    let pre_tree = Tree::new(&root, &format!("s1v-pre-{}", res.case), &pre_refs).unwrap();
    let post_tree = Tree::new(&root, &format!("s1v-post-{}", res.case), &post_refs).unwrap();
    let mains: Vec<&str> = res
        .pre_files
        .keys()
        .filter(|k| {
            Path::new(k).extension().is_some_and(|e| e.eq_ignore_ascii_case("cpp"))
                && !k.starts_with("dep/")
        })
        .map(String::as_str)
        .collect();
    let observers: Vec<(&str, &[&str])> = mains.iter().map(|m| (*m, &[][..])).collect();
    let to = &rule.to;
    let parent = MigrateRule::format_path(&to[..to.len() - 1]);
    let name = String::from_utf8_lossy(&to[to.len() - 1]).into_owned();
    let declared = format!(
        "relocate {} => {}:: {name}\n",
        MigrateRule::format_path(&rule.from),
        if parent.is_empty() { String::new() } else { format!("{parent} ") }
    );
    let img = common::verify_cli::Image {
        pre: pre_tree.root(),
        post: post_tree.root(),
        observers: &observers,
        declared: &declared,
        kept_keys: &res.kept_keys,
        std: "c++20",
    };
    let work = root.join(format!("s1v-work-{}-{}", res.case, std::process::id()));
    (common::verify_cli::verify_image(&work, &img), work)
}

/// `slip verify` rejects `res`'s image, saying `why` (a P1 the planner
/// accepted, or an I case: verify rejects a correct image). Skipped, with
/// one line, when there is no `slip` executable (an error under
/// `SLIP_REQUIRE_ALL=1`).
fn s1_verify_rejects(res: &CaseResult, why: &str) {
    match s1_verify(res) {
        (common::verify_cli::Outcome::Rejected(got), work) => {
            assert!(got.contains(why), "{}: verify rejects, but not for `{why}`: {got}", res.case);
            let _ = std::fs::remove_dir_all(work);
        }
        (common::verify_cli::Outcome::Verified, _) => {
            panic!("{}: slip verify now accepts this carried image: flip the test", res.case)
        }
        (common::verify_cli::Outcome::Skipped(r), _) => {
            eprintln!("{}: verify skipped: {r}", res.case);
        }
    }
}

/// A carried P1 or I case: `name` is accepted with today's post-image
/// (pinned in `S1_EXPECT`), and verify rejects it saying `why`.
fn s1_carried(name: &str, why: &str) -> CaseResult {
    let res = fr2_run(name);
    let set = res.edit_set.as_ref().expect("edit set");
    assert_eq!(set.state, SetState::Accepted, "{}", res.summary());
    s1_verify_rejects(&res, why);
    res
}

/// e1l, the control of e1f and of this section's verify check: the same
/// member `+` from a template with a fresh `acme` (no dependency) is
/// accepted, compiles, and `slip verify` accepts it, so a rejection above
/// is the image's, not the check's.
#[test]
fn s1_e1l_member_op_dependent_to_fresh_control() {
    let res = fr2_run("e1l-member-op-dependent-to-fresh-control");
    assert_clang_runs_post(&res);
    match s1_verify(&res) {
        (common::verify_cli::Outcome::Rejected(got), _) => panic!("e1l: verify rejects: {got}"),
        (common::verify_cli::Outcome::Skipped(r), _) => eprintln!("e1l: verify skipped: {r}"),
        (common::verify_cli::Outcome::Verified, _) => {}
    }
}

/// The pin join (re-check e, N): a rendered refusal joins its pins with
/// `", "`, which a signature also holds, so e01's two pins split into three
/// (`legacy::operator==(const legacy::P &` and `const legacy::P &)`), and a
/// cure loop staying them named no unit (e1m's loop broke on it). The
/// driver gives each line's pins as a list (`CaseResult::refusal_pins`);
/// `fr4_cure`, `nd2_cure` and `relocate_refusals`' pin loop read it.
#[test]
fn s1_pin_lists_are_not_split_at_a_signature_comma() {
    let n = "e01-rewritten-ne-dep-gain";
    let res = fr2_run(n);
    let lists: Vec<&Vec<String>> = res.refusal_pins.values().collect();
    assert_eq!(
        lists,
        [&vec![
            "legacy::P".to_owned(),
            "legacy::operator==(const legacy::P &, const legacy::P &)".to_owned()
        ]],
        "{n}"
    );
    assert_eq!(res.refusal_pins.len(), res.rendered_refusals.len());
}

/// w-e1. Class P1-a (P1-2 block identity, narrowed, not closed): the N-D2
/// guard checks the blocks of `d` and `first(d)` only, never a stayer's
/// other declarations. `stay legacy::S`; `S::f`'s out-of-line definition
/// sits in a block with the mover `m` and is renamed (`clang++-19`:
/// undeclared identifier `S`). Design §5 row "P1-a (w-e1, w-e4, n-e9,
/// n-e10), s6, w-e5". Flipped by S2 (H at the fold: a block refusal whose
/// cure converges).
#[test]
fn s1_w_e1_ool_member_def_in_mixed_block_class_stays() {
    s1_carried(
        "w-e1-ool-member-def-in-mixed-block-class-stays",
        "no unit of the post-images is named `[class] legacy::S`",
    );
}

/// w-e4. Class P1-a (P1-2, narrowed): `stay legacy::g(int)`, `g` first
/// declared as a friend in `S`, its definition in a block with the mover
/// `m`; the definition is renamed (`clang++-19`: no member named `g` in
/// `legacy`). Design §5 row "P1-a (w-e1, w-e4, n-e9, n-e10), s6, w-e5".
/// Flipped by S2.
#[test]
fn s1_w_e4_friend_first_in_class_def_in_mixed_block() {
    s1_carried(
        "w-e4-friend-first-in-class-def-in-mixed-block",
        "no unit of the post-images is named `[function] legacy::g(int)`",
    );
}

/// w-e5. Class s6 (carried N-D2: a stayer's declaration no row names):
/// `stay legacy::g(int)`, `g`'s friend declaration in the moving class `S`;
/// the stay is not honoured where `S` moves. Design §5 row "P1-a (w-e1,
/// w-e4, n-e9, n-e10), s6, w-e5". Flipped by S2.
#[test]
fn s1_w_e5_friend_first_in_moving_class_def_alone() {
    s1_carried(
        "w-e5-friend-first-in-moving-class-def-alone",
        "no unit of the post-images is named `[class] legacy::S`",
    );
}

/// n-e9. Class P1-a (N-D2 guard, narrowed): `stay legacy::g(int)`, declared
/// alone, defined in a block with the mover `m`; the definition is renamed
/// and `legacy::g` is never defined (`clang++-19`: the `static_assert`
/// fails). Design §5 row "P1-a (w-e1, w-e4, n-e9, n-e10), s6, w-e5".
/// Flipped by S2.
#[test]
fn s1_n_e9_fn_decl_alone_def_in_mixed_block_call_after_both() {
    s1_carried(
        "n-e9-fn-decl-alone-def-in-mixed-block-call-after-both",
        "no unit of the post-images is named `[function] legacy::g(int)`",
    );
}

/// n-e10. Class P1-a (N-D2 guard, narrowed), the common shape: `g` declared
/// in a header, defined in a mixed block of the `.cpp`. The image compiles
/// and fails at link time (`legacy::g(int)` undefined); verify reports a
/// mismatch with `legacy::g(int)` indeterminate. Design §5 row "P1-a (w-e1,
/// w-e4, n-e9, n-e10), s6, w-e5". Flipped by S2.
#[test]
fn s1_n_e10_fn_decl_in_header_alone_def_in_mixed_block_no_use_after() {
    s1_carried(
        "n-e10-fn-decl-in-header-alone-def-in-mixed-block-no-use-after",
        "indeterminate legacy::g(int)",
    );
}

/// d-e1. Class P1-b (M4-R4, narrowed): `namespace B = legacy::A;` where
/// `legacy::A` aliases `x` and everything moves; `resolve_qualifier_post`
/// has no answer, so `relative_target_dangles` keeps the alias
/// (`clang++-19`: undeclared identifier `legacy`). Design §5 row "P1-b
/// (d-e1, d-e15)". Flipped by S2b (a refusal), then S5 (the edit, on
/// KQ-A).
#[test]
fn s1_d_e1_alias_of_alias_all_move() {
    s1_carried("d-e1-alias-of-alias-all-move", "use of undeclared identifier 'legacy'");
}

/// d-e15. Class P1-b (M4-R4, narrowed): d-e1's alias inside a function
/// body. Design §5 row "P1-b (d-e1, d-e15)". Flipped by S2b, then S5.
#[test]
fn s1_d_e15_alias_to_alias_all_move_fn_scope() {
    s1_carried("d-e15-alias-to-alias-all-move-fn-scope", "use of undeclared identifier 'legacy'");
}

/// d-e12. Class P1-c (M4-R4, narrowed): `namespace_openings_fate` and
/// `post_namespace_exists` answer per translation unit, not per point:
/// `namespace A = legacy::x;` comes after `m.h` (whose `x::y` moves) and
/// before `s.h` (whose `x::z` stays), so no opening of `legacy::x` exists
/// where the alias is (`clang++-19`: undeclared identifier `legacy`).
/// Design §5 row "P1-c (d-e12, d-e13)". Flipped by S5 (KQ-A at the pin).
#[test]
fn s1_d_e12_alias_before_late_staying_opening() {
    s1_carried(
        "d-e12-alias-before-late-staying-opening",
        "no unit of the post-images is named `[variable] legacy::x::z`",
    );
}

/// d-e13. Class P1-c (M4-R4, narrowed): d-e12 with a using-directive.
/// Design §5 row "P1-c (d-e12, d-e13)". Flipped by S5.
#[test]
fn s1_d_e13_directive_before_late_staying_opening() {
    s1_carried(
        "d-e13-directive-before-late-staying-opening",
        "no unit of the post-images is named `[variable] legacy::x::z`",
    );
}

/// e1f. Class P1-d (P1-1 member operators, narrowed): a member `+` reached
/// from a template (`k<legacy::P>()`, a dependent row) does not take P1-1's
/// refusal; after the move a dependency's `acme::operator+` template wins
/// (`clang++-19`: 2, not 1). Control e1l (no dependency) is verified.
/// Design §5 row "P1-d (e1f)". Flipped by S2b (a refusal), then S6 (KQ-B).
#[test]
fn s1_e1f_member_op_in_template_dependent_dep_template() {
    s1_carried(
        "e1f-member-op-in-template-dependent-dep-template",
        "static assertion failed due to requirement 'k<acme::P>() == 1'",
    );
}

/// e1h. Class P1-e (no stop-scope model): the stayer
/// `legacy::operator+(other::Q, const char *)` hid the global
/// `::operator+(Q, int)` from `legacy::k()`; once `k` moves to `acme` the
/// global is found again and beats the member `Q::operator+(long)`
/// (`clang++-19`: 2, not 1). Design §5 row "P1-e (e1h, e1i)". Flipped by S6
/// (with WP-3886's H3 and KQ-B).
#[test]
fn s1_e1h_member_selected_staying_legacy_op_unhides_global() {
    s1_carried(
        "e1h-member-selected-staying-legacy-op-unhides-global",
        "no unit of the post-images is named `[function] legacy::operator+(other::Q, const char *)`",
    );
}

/// e1i. Class P1-e: e1h with the selected operator found by ADL in
/// `other`. Design §5 row "P1-e (e1h, e1i)". Flipped by S6.
#[test]
fn s1_e1i_adl_selected_staying_legacy_op_unhides_global() {
    s1_carried(
        "e1i-adl-selected-staying-legacy-op-unhides-global",
        "no unit of the post-images is named `[function] legacy::operator+(other::Q, const char *)`",
    );
}

/// e1j. Class N-C1 (carried; e1h's identifier twin): the stayer
/// `legacy::g(other::Q, const char *)` hid `::g(Q, int)`; after the move
/// `g(other::Q{}, 1)` finds it (`clang++-19`: 2, not 1). Design §5 row
/// "e1j, m3c, k1–k5, k10, c3d, mt-c3f (N-C1)". Flipped by S7 (KQ-C).
#[test]
fn s1_e1j_ident_adl_selected_staying_legacy_fn_unhides_global() {
    s1_carried(
        "e1j-ident-adl-selected-staying-legacy-fn-unhides-global",
        "no unit of the post-images is named `[function] legacy::g(other::Q, const char *)`",
    );
}

/// m3c. Class N-C1 (carried), under `legacy => outer::mid::acme`: the moved
/// `k()` finds `outer::g(long)` above `to`, which hides `::g(int)`
/// (`clang++-19`: 2, not 1). The image is diagnosed, so declare finds no
/// unit for the rule's parent. Design §5 row "e1j, m3c, k1–k5, k10, c3d,
/// mt-c3f (N-C1)". Flipped by S7.
#[test]
fn s1_m3c_ident_call_outer_hides_global() {
    s1_carried(
        "m3c-ident-call-outer-hides-global",
        "no unit of the post-images is named `outer::mid`",
    );
}

/// e1d. Class f1c (carried: no row for a builtin-selected operator): a
/// conversion to `int` then the builtin `==`; the dependency's
/// `acme::operator==(const T&, int)` template wins after the move
/// (`clang++-19`: the `static_assert` fails). Design §5 row "e1d, f1c".
/// Flipped by S6 (on WP-3849's rows at the pin).
#[test]
fn s1_e1d_conversion_op_in_comparison_dep_template() {
    s1_carried(
        "e1d-conversion-op-in-comparison-dep-template",
        "static assertion failed due to requirement 'k()'",
    );
}

/// n-e13. Class P2-1 (a stay no pin can cure): a block whose parsed members
/// all stay is `Mixed` only because of an unread skipped group
/// (`#ifdef NEVER_DEFINED`), so `plan_blocks` renames it and the N-D2 guard
/// refuses `stay_not_honoured` with no mover to pin. Design §1 row "P2-1
/// (n-e13, n-e14)"; §5: not a P1 row (P2-1 does not block the merge).
/// Flipped by S2 (D-skip: the block is `AllStayers`, accepted and
/// verified).
#[test]
fn s1_n_e13_all_stay_block_with_skipped_group() {
    let n = "n-e13-all-stay-block-with-skipped-group";
    fr2_run(n);
    assert_cause(n, "stay_not_honoured");
}

/// n-e14. Class P2-1: n-e13 with a mover in a separate block; refused the
/// same way, `pin none`. Design §1 row "P2-1 (n-e13, n-e14)". Flipped by S2.
#[test]
fn s1_n_e14_stay_plus_mover_elsewhere_skipped_group() {
    let n = "n-e14-stay-plus-mover-elsewhere-skipped-group";
    fr2_run(n);
    assert_cause(n, "stay_not_honoured");
}

/// n-e8. Class P2-2 (a second population): `block_mover_pins_of_opening`
/// counts only members whose lexical context is a namespace, so the mover
/// `m`, written inside `extern "C++" {}`, is not pinned: refused
/// `stay_not_honoured`, `pin none`, although `stay legacy::m` cures it (shown
/// here). Design §1 row "P2-2 (n-e8)". Flipped by S2 (pins from the members
/// fact: a block refusal pinning `legacy::m`).
#[test]
fn s1_n_e8_movers_only_in_extern_cpp_block() {
    let n = "n-e8-movers-only-in-extern-cpp-block";
    fr2_run(n);
    assert_cause(n, "stay_not_honoured");
    fr2_cured(n, "stay legacy::m");
}

/// n-e15. The killer of mutant E3 (`lexical_namespace` stops at a linkage
/// specification), class A (the wrong model, design §0 item 1): the stayer
/// `y` is written inside `extern "C++" {}` in a block with the mover `m`.
/// Today the guard sees the block through the linkage specification and
/// refuses `stay_not_honoured`, pinning `legacy::m`, which cures; under E3
/// the plan was accepted and the stay dropped (`acme::y`). Design §5: not a
/// P1 row. Changed by S2 (a block refusal, pinned from the members fact).
#[test]
fn s1_n_e15_stayer_in_extern_cpp_in_moving_block() {
    let n = "n-e15-stayer-in-extern-cpp-in-moving-block";
    let res = fr2_run(n);
    assert_cause(n, "stay_not_honoured");
    assert_eq!(fr4_cure(n, &res), "stay legacy::m", "{n}");
}

/// e1k. Class P3-1 (over-refusal): `other::Q{} + 1` at global scope, where
/// nothing moves, refuses `kiln/operator-candidates`, `pin none`, because a
/// dependency declares `acme` and `operator_gain_consulted` asks whenever a
/// member operator row has no associated set. Design §1 row "P3-1 (e1k,
/// mt-e2d)". Flipped by S6 (KQ-B: kept).
#[test]
fn s1_e1k_member_op_untouched_ctx_to_exists() {
    let n = "e1k-member-op-untouched-ctx-to-exists";
    fr2_run(n);
    assert_cause(n, "kiln/operator-candidates");
}

/// mt-e2d. Class P3-1 (over-refusal): e1k under `legacy => outer::acme`,
/// refused `kiln/namespace-lookup`, `pin none`. Design §1 row "P3-1 (e1k,
/// mt-e2d)". Flipped by S6.
#[test]
fn s1_mt_e2d_member_op_untouched_ctx() {
    let n = "mt-e2d-member-op-untouched-ctx";
    fr2_run(n);
    assert_cause(n, "kiln/namespace-lookup");
}

/// d-e7. Class I (verify rejects a correct image): the alias target
/// `legacy::x`'s only staying part (`z`) is in another header; the image
/// compiles and keeps every value, and verify reports `changed A`. Design
/// §1 row "I (d-e7, d-e8)". Flipped by verify-U (the image then verifies).
#[test]
fn s1_d_e7_alias_target_staying_part_other_header() {
    let res = s1_carried("d-e7-alias-target-staying-part-other-header", "changed A");
    assert_clang_runs_post(&res);
}

/// d-e8. Class I: d-e7 with a using-directive; verify reports the
/// directive removed and added. Design §1 row "I (d-e7, d-e8)". Flipped by
/// verify-U.
#[test]
fn s1_d_e8_directive_target_staying_part_other_header() {
    let res = s1_carried(
        "d-e8-directive-target-staying-part-other-header",
        "removed <using_directive legacy::x>",
    );
    assert_clang_runs_post(&res);
}

const S1_DEP_PLUS: &str = "#pragma once\nnamespace acme { template <class T> constexpr int operator+(T&, T&) { return 2; } }\n";

const S1_PROBES: &[Fr2Probe] = &[
    Fr2Probe {
        name: "e1l-member-op-dependent-to-fresh-control",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace legacy { struct P { constexpr int operator+(const P&) const { return 1; } }; }\ntemplate <class T> constexpr int k() { T a{}, b{}; return a + b; }\nstatic_assert(k<legacy::P>() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "w-e1-ool-member-def-in-mixed-block-class-stays",
        policy: "stay legacy::S\n",
        files: &[(
            "a.cpp",
            "namespace legacy { struct S { constexpr int f() const; }; }\nnamespace legacy { constexpr int S::f() const { return 1; } constexpr int m = 0; }\nconstexpr int u() { return legacy::S{}.f() + legacy::m; }\nstatic_assert(u() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "w-e4-friend-first-in-class-def-in-mixed-block",
        policy: "stay legacy::g(int)\n",
        files: &[(
            "a.cpp",
            "namespace legacy { struct S { friend constexpr int g(int); }; }\nnamespace legacy { constexpr int g(int x) { return x; } constexpr int m = 0; }\nconstexpr int u() { return legacy::g(1) + legacy::m; }\nstatic_assert(u() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "w-e5-friend-first-in-moving-class-def-alone",
        policy: "stay legacy::g(int)\n",
        files: &[(
            "a.cpp",
            "namespace legacy { struct S { friend constexpr int g(int); }; constexpr int m = 0; }\nnamespace legacy { constexpr int g(int x) { return x; } }\nconstexpr int u() { return legacy::g(1) + legacy::m; }\nstatic_assert(u() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "n-e9-fn-decl-alone-def-in-mixed-block-call-after-both",
        policy: "stay legacy::g(int)\n",
        files: &[(
            "a.cpp",
            "namespace legacy { constexpr int g(int); }\nnamespace legacy { constexpr int g(int x) { return x; } constexpr int m = 0; }\nconstexpr int u() { return legacy::g(1) + legacy::m; }\nstatic_assert(u() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "n-e10-fn-decl-in-header-alone-def-in-mixed-block-no-use-after",
        policy: "stay legacy::g(int)\n",
        files: &[
            ("h.h", "#pragma once\nnamespace legacy { int g(int); }\n"),
            (
                "a.cpp",
                "#include \"h.h\"\nint u() { return legacy::g(1); }\nnamespace legacy { int g(int x) { return x; } int m = 0; }\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "n-e8-movers-only-in-extern-cpp-block",
        policy: "stay legacy::y\n",
        files: &[(
            "a.cpp",
            "namespace legacy { constexpr int y = 1; extern \"C++\" { constexpr int m = 0; } }\nconstexpr int u() { return legacy::y + legacy::m; }\nstatic_assert(u() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "n-e13-all-stay-block-with-skipped-group",
        policy: "stay legacy::y\n",
        files: &[
            (
                "h.h",
                "#pragma once\nnamespace legacy {\nconstexpr int y = 1;\n#ifdef NEVER_DEFINED\nint z;\n#endif\n}\n",
            ),
            (
                "a.cpp",
                "#include \"h.h\"\nconstexpr int u() { return legacy::y; }\nstatic_assert(u() == 1);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "n-e14-stay-plus-mover-elsewhere-skipped-group",
        policy: "stay legacy::y\n",
        files: &[
            (
                "h.h",
                "#pragma once\nnamespace legacy {\nconstexpr int y = 1;\n#ifdef NEVER_DEFINED\nint z;\n#endif\n}\nnamespace legacy { constexpr int m = 2; }\n",
            ),
            (
                "a.cpp",
                "#include \"h.h\"\nconstexpr int u() { return legacy::y + legacy::m; }\nstatic_assert(u() == 3);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "n-e15-stayer-in-extern-cpp-in-moving-block",
        policy: "stay legacy::y\n",
        files: &[(
            "a.cpp",
            "namespace legacy { extern \"C++\" { constexpr int y = 1; } constexpr int m = 0; }\nconstexpr int u() { return legacy::y + legacy::m; }\nstatic_assert(u() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "d-e1-alias-of-alias-all-move",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace legacy { namespace x { constexpr int y = 1; } namespace A = x; }\nnamespace B = legacy::A;\nconstexpr int u() { return B::y; }\nstatic_assert(u() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "d-e15-alias-to-alias-all-move-fn-scope",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace legacy { namespace x { constexpr int y = 1; } namespace A = x; }\nconstexpr int u() { namespace B = legacy::A; return B::y; }\nstatic_assert(u() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "d-e12-alias-before-late-staying-opening",
        policy: "stay legacy::x::z\n",
        files: &[
            ("m.h", "#pragma once\nnamespace legacy { namespace x { constexpr int y = 1; } }\n"),
            ("s.h", "#pragma once\nnamespace legacy { namespace x { constexpr int z = 2; } }\n"),
            (
                "a.cpp",
                "#include \"m.h\"\nnamespace A = legacy::x;\n#include \"s.h\"\nconstexpr int u() { return A::z; }\nstatic_assert(u() == 2);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "d-e13-directive-before-late-staying-opening",
        policy: "stay legacy::x::z\n",
        files: &[
            ("m.h", "#pragma once\nnamespace legacy { namespace x { constexpr int y = 1; } }\n"),
            ("s.h", "#pragma once\nnamespace legacy { namespace x { constexpr int z = 2; } }\n"),
            (
                "a.cpp",
                "#include \"m.h\"\nusing namespace legacy::x;\n#include \"s.h\"\nconstexpr int u() { return z; }\nstatic_assert(u() == 2);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "d-e7-alias-target-staying-part-other-header",
        policy: "stay legacy::x::z\n",
        files: &[
            ("h.h", "#pragma once\nnamespace legacy { namespace x { constexpr int z = 2; } }\n"),
            (
                "a.cpp",
                "#include \"h.h\"\nnamespace legacy { namespace x { constexpr int y = 1; } }\nnamespace A = legacy::x;\nconstexpr int u() { return A::y + A::z; }\nstatic_assert(u() == 3);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "d-e8-directive-target-staying-part-other-header",
        policy: "stay legacy::x::z\n",
        files: &[
            ("h.h", "#pragma once\nnamespace legacy { namespace x { constexpr int z = 2; } }\n"),
            (
                "a.cpp",
                "#include \"h.h\"\nnamespace legacy { namespace x { constexpr int y = 1; } }\nusing namespace legacy::x;\nconstexpr int u() { return y + z; }\nstatic_assert(u() == 3);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "e1d-conversion-op-in-comparison-dep-template",
        policy: "",
        files: &[
            (
                "dep/d.h",
                "#pragma once\nnamespace acme { template <class T> constexpr bool operator==(const T&, int) { return false; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/d.h\"\nnamespace legacy { struct P { constexpr operator int() const { return 0; } }; }\nconstexpr bool k() { return legacy::P{} == 0; }\nstatic_assert(k());\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "e1f-member-op-in-template-dependent-dep-template",
        policy: "",
        files: &[
            ("dep/d.h", S1_DEP_PLUS),
            (
                "a.cpp",
                "#include \"dep/d.h\"\nnamespace legacy { struct P { constexpr int operator+(const P&) const { return 1; } }; }\ntemplate <class T> constexpr int k() { T a{}, b{}; return a + b; }\nstatic_assert(k<legacy::P>() == 1);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "e1h-member-selected-staying-legacy-op-unhides-global",
        policy: "stay legacy::operator+(other::Q, const char *)\n",
        files: &[(
            "a.cpp",
            "namespace other { struct Q { constexpr int operator+(long) const { return 1; } }; }\nconstexpr int operator+(other::Q, int) { return 2; }\nnamespace legacy { constexpr int operator+(other::Q, const char*) { return 3; } }\nnamespace legacy { constexpr int k() { return other::Q{} + 1; } }\nstatic_assert(legacy::k() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "e1i-adl-selected-staying-legacy-op-unhides-global",
        policy: "stay legacy::operator+(other::Q, const char *)\n",
        files: &[(
            "a.cpp",
            "namespace other { struct Q {}; constexpr int operator+(Q, long) { return 1; } }\nconstexpr int operator+(other::Q, int) { return 2; }\nnamespace legacy { constexpr int operator+(other::Q, const char*) { return 3; } }\nnamespace legacy { constexpr int k() { return other::Q{} + 1; } }\nstatic_assert(legacy::k() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "e1j-ident-adl-selected-staying-legacy-fn-unhides-global",
        policy: "stay legacy::g(other::Q, const char *)\n",
        files: &[(
            "a.cpp",
            "namespace other { struct Q {}; constexpr int g(Q, long) { return 1; } }\nconstexpr int g(other::Q, int) { return 2; }\nnamespace legacy { constexpr int g(other::Q, const char*) { return 3; } }\nnamespace legacy { constexpr int k() { return g(other::Q{}, 1); } }\nstatic_assert(legacy::k() == 1);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "e1k-member-op-untouched-ctx-to-exists",
        policy: "",
        files: &[
            ("dep/d.h", "#pragma once\nnamespace acme { constexpr int unrelated = 0; }\n"),
            (
                "a.cpp",
                "#include \"dep/d.h\"\nnamespace other { struct Q { constexpr int operator+(int) const { return 1; } }; }\nconstexpr int u() { return other::Q{} + 1; }\nnamespace legacy { constexpr int m = 0; }\nstatic_assert(u() == 1 + legacy::m);\n",
            ),
        ],
        observers: None,
    },
    Fr2Probe {
        name: "mt-e2d-member-op-untouched-ctx",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace other { struct Q { constexpr int operator+(int) const { return 1; } }; }\nconstexpr int u() { return other::Q{} + 1; }\nnamespace legacy { constexpr int m = 0; }\nstatic_assert(u() == 1 + legacy::m);\n",
        )],
        observers: None,
    },
    Fr2Probe {
        name: "m3c-ident-call-outer-hides-global",
        policy: "",
        files: &[(
            "a.cpp",
            "namespace outer { constexpr int g(long) { return 2; } }\nconstexpr int g(int) { return 1; }\nnamespace legacy { constexpr int k() { return g(0); } }\nstatic_assert(legacy::k() == 1);\n",
        )],
        observers: None,
    },
];

#[allow(clippy::type_complexity)]
const S1_EXPECT: &[(&str, &str, &[&str], &[(&str, &str)])] = &[
    (
        "e1l-member-op-dependent-to-fresh-control",
        "verified",
        &[],
        &[(
            "a.cpp",
            "namespace acme { struct P { constexpr int operator+(const P&) const { return 1; } }; }\ntemplate <class T> constexpr int k() { T a{}, b{}; return a + b; }\nstatic_assert(k<acme::P>() == 1);\n",
        )],
    ),
    (
        "w-e1-ool-member-def-in-mixed-block-class-stays",
        "verified",
        &[],
        &[(
            "a.cpp",
            "namespace legacy { struct S { constexpr int f() const; }; }\nnamespace acme { constexpr int S::f() const { return 1; } constexpr int m = 0; }\nconstexpr int u() { return legacy::S{}.f() + acme::m; }\nstatic_assert(u() == 1);\n",
        )],
    ),
    (
        "w-e4-friend-first-in-class-def-in-mixed-block",
        "verified",
        &[],
        &[(
            "a.cpp",
            "namespace legacy { struct S { friend constexpr int g(int); }; }\nnamespace acme { constexpr int g(int x) { return x; } constexpr int m = 0; }\nconstexpr int u() { return legacy::g(1) + acme::m; }\nstatic_assert(u() == 1);\n",
        )],
    ),
    (
        "w-e5-friend-first-in-moving-class-def-alone",
        "verified",
        &[],
        &[(
            "a.cpp",
            "namespace acme { struct S { friend constexpr int g(int); }; constexpr int m = 0; }\nnamespace legacy { constexpr int g(int x) { return x; } }\nconstexpr int u() { return legacy::g(1) + acme::m; }\nstatic_assert(u() == 1);\n",
        )],
    ),
    (
        "n-e9-fn-decl-alone-def-in-mixed-block-call-after-both",
        "verified",
        &[],
        &[(
            "a.cpp",
            "namespace legacy { constexpr int g(int); }\nnamespace acme { constexpr int g(int x) { return x; } constexpr int m = 0; }\nconstexpr int u() { return legacy::g(1) + acme::m; }\nstatic_assert(u() == 1);\n",
        )],
    ),
    (
        "n-e10-fn-decl-in-header-alone-def-in-mixed-block-no-use-after",
        "verified",
        &[],
        &[(
            "a.cpp",
            "#include \"h.h\"\nint u() { return legacy::g(1); }\nnamespace acme { int g(int x) { return x; } int m = 0; }\n",
        )],
    ),
    (
        "n-e8-movers-only-in-extern-cpp-block",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:28 pin none"],
        &[],
    ),
    (
        "n-e13-all-stay-block-with-skipped-group",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:28 pin none"],
        &[],
    ),
    (
        "n-e14-stay-plus-mover-elsewhere-skipped-group",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:28 pin none"],
        &[],
    ),
    (
        "n-e15-stayer-in-extern-cpp-in-moving-block",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:28 pin legacy::m"],
        &[],
    ),
    (
        "d-e1-alias-of-alias-all-move",
        "verified",
        &[],
        &[(
            "a.cpp",
            "namespace acme { namespace x { constexpr int y = 1; } namespace A = x; }\nnamespace B = legacy::A;\nconstexpr int u() { return acme::x::y; }\nstatic_assert(u() == 1);\n",
        )],
    ),
    (
        "d-e15-alias-to-alias-all-move-fn-scope",
        "verified",
        &[],
        &[(
            "a.cpp",
            "namespace acme { namespace x { constexpr int y = 1; } namespace A = x; }\nconstexpr int u() { namespace B = legacy::A; return acme::x::y; }\nstatic_assert(u() == 1);\n",
        )],
    ),
    (
        "d-e12-alias-before-late-staying-opening",
        "verified",
        &[],
        &[("m.h", "#pragma once\nnamespace acme { namespace x { constexpr int y = 1; } }\n")],
    ),
    (
        "d-e13-directive-before-late-staying-opening",
        "verified",
        &[],
        &[("m.h", "#pragma once\nnamespace acme { namespace x { constexpr int y = 1; } }\n")],
    ),
    (
        "d-e7-alias-target-staying-part-other-header",
        "verified",
        &[],
        &[(
            "a.cpp",
            "#include \"h.h\"\nnamespace acme { namespace x { constexpr int y = 1; } }\nnamespace A = legacy::x;\nconstexpr int u() { return acme::x::y + A::z; }\nstatic_assert(u() == 3);\n",
        )],
    ),
    (
        "d-e8-directive-target-staying-part-other-header",
        "verified",
        &[],
        &[(
            "a.cpp",
            "#include \"h.h\"\nnamespace acme { namespace x { constexpr int y = 1; } }\nusing namespace legacy::x;\nconstexpr int u() { return acme::x::y + z; }\nstatic_assert(u() == 3);\n",
        )],
    ),
    (
        "e1d-conversion-op-in-comparison-dep-template",
        "verified",
        &[],
        &[(
            "a.cpp",
            "#include \"dep/d.h\"\nnamespace acme { struct P { constexpr operator int() const { return 0; } }; }\nconstexpr bool k() { return acme::P{} == 0; }\nstatic_assert(k());\n",
        )],
    ),
    (
        "e1f-member-op-in-template-dependent-dep-template",
        "verified",
        &[],
        &[(
            "a.cpp",
            "#include \"dep/d.h\"\nnamespace acme { struct P { constexpr int operator+(const P&) const { return 1; } }; }\ntemplate <class T> constexpr int k() { T a{}, b{}; return a + b; }\nstatic_assert(k<acme::P>() == 1);\n",
        )],
    ),
    (
        "e1h-member-selected-staying-legacy-op-unhides-global",
        "verified",
        &[],
        &[(
            "a.cpp",
            "namespace other { struct Q { constexpr int operator+(long) const { return 1; } }; }\nconstexpr int operator+(other::Q, int) { return 2; }\nnamespace legacy { constexpr int operator+(other::Q, const char*) { return 3; } }\nnamespace acme { constexpr int k() { return other::Q{} + 1; } }\nstatic_assert(acme::k() == 1);\n",
        )],
    ),
    (
        "e1i-adl-selected-staying-legacy-op-unhides-global",
        "verified",
        &[],
        &[(
            "a.cpp",
            "namespace other { struct Q {}; constexpr int operator+(Q, long) { return 1; } }\nconstexpr int operator+(other::Q, int) { return 2; }\nnamespace legacy { constexpr int operator+(other::Q, const char*) { return 3; } }\nnamespace acme { constexpr int k() { return other::Q{} + 1; } }\nstatic_assert(acme::k() == 1);\n",
        )],
    ),
    (
        "e1j-ident-adl-selected-staying-legacy-fn-unhides-global",
        "verified",
        &[],
        &[(
            "a.cpp",
            "namespace other { struct Q {}; constexpr int g(Q, long) { return 1; } }\nconstexpr int g(other::Q, int) { return 2; }\nnamespace legacy { constexpr int g(other::Q, const char*) { return 3; } }\nnamespace acme { constexpr int k() { return g(other::Q{}, 1); } }\nstatic_assert(acme::k() == 1);\n",
        )],
    ),
    (
        "e1k-member-op-untouched-ctx-to-exists",
        "refused",
        &["refuse(unsupported_role) a.cpp:3:39 pin none"],
        &[],
    ),
    (
        "mt-e2d-member-op-untouched-ctx",
        "refused",
        &["refuse(unsupported_role) a.cpp:2:39 pin none"],
        &[],
    ),
    (
        "m3c-ident-call-outer-hides-global",
        "verified",
        &[],
        &[(
            "a.cpp",
            "namespace outer { constexpr int g(long) { return 2; } }\nconstexpr int g(int) { return 1; }\nnamespace outer::mid::acme { constexpr int k() { return g(0); } }\nstatic_assert(outer::mid::acme::k() == 1);\n",
        )],
    ),
];
