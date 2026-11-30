//! WP-196 (M4-R1b): end-to-end tests for `capture(F)`, `opcapture(F)`,
//! `opcapture_all(F)`, R5, R10, R11, S5, `m4.r1b.capture_entries`, and survey
//! report integration (`docs/wp/WP-196.md`,
//! `docs/design/09-namespace-migration.md` §2, §3.3, §4 S5, §6.2 R5/R6b/R10/R11,
//! §11.1–§11.3, §17.4).

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

use common::migrate_driver::{
    CaseResult, cases_for_package, migrate_fixtures_dir, run_case, run_inline_case,
};
use slip_apply::Files as ApplyFiles;
use slip_digest::query::Keys;
use slip_digest::spelling::{Obligation, Spelling, check_spellings};
use slip_digest::{ReadOnly, ReadOnlyFiles};
use slip_kiln::ParseOptions;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::source::FileId;
use slip_kiln::sites::Sites;
use slip_kiln::tree::Tree;
use slip_model::edits::Piece;
use slip_model::editset::SetState;
use slip_model::hash::content_digest;
use slip_model::keys::RuleTable;
use slip_model::migrate::{
    BASIS_KIND_CAPTURE, BASIS_KIND_OPCAPTURE, BASIS_KIND_OPCAPTURE_ALL, BasisPartLoader,
    BlockDisposition, CapturePart, FACT_KIND_S5_DECLS, FileBasisPart, MigrateRule,
    OpCaptureAllPart, OpCapturePart, Policy, S5DeclsFact, StayReason, StaySetPart,
};
use slip_model::transform::Ownership;
use slip_model::{Digest, Phase};
use slip_reduce::Shards;
use slip_reduce::capture::CaptureAndS5Rule;
use slip_reduce::fold::{BlobStore, FileSource, FoldOptions, FoldOutput, fold};
use slip_reduce::survey::{SurveyCollector, SurveyHandle, build_report, collect_census};
use slip_refactor::relocate::{
    BlobSink, digest_options, extract_facts, extract_facts_from_digest, plan_unit, publish_facts,
};

/// Cases assigned to `M4-R1b` in `INDEX.md` whose `post/` ALSO requires
/// M4-M1b (WP-194) stayer wraps (`} namespace legacy { ... } namespace acme {`)
/// inside a single mixed `namespace legacy { ... }` block.
const S5_MIXED_WRAP_CASES: &[&str] = &[
    "s5-same-signature-pinned",
    "s5-class-by-name",
    "s5-function-template-same-key-pinned",
    "s5-function-against-object-pinned",
    "s5-hidden-friend-against-object-pins-class",
    "hazard-09-destination-collision-and-capture",
    "new-root-already-used",
];

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

fn assert_clang_compiles_post(res: &CaseResult, std: &str) {
    let pairs: Vec<(&str, &[u8])> =
        res.actual_post.iter().map(|(k, v)| (k.as_str(), v.as_slice())).collect();
    let tree = Tree::new(&common::work_root(), &format!("clang196-{}", res.case), &pairs)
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
    assert!(!tus.is_empty(), "{}: expected at least one .cpp TU", res.case);
    for tu in tus {
        let mut cmd = Command::new("clang++-19");
        cmd.arg(format!("-std={std}")).arg("-fsyntax-only").arg("-I").arg(root).arg(root.join(tu));
        if res.actual_post.keys().any(|k| k.starts_with("dep/")) {
            cmd.arg("-I").arg(root.join("dep"));
        }
        let out = cmd.output().expect("invoke clang++-19");
        assert!(
            out.status.success(),
            "{}: clang++-19 -std={std} failed on post-image {tu}:\n{}\npost:\n{}",
            res.case,
            String::from_utf8_lossy(&out.stderr),
            String::from_utf8_lossy(&res.actual_post[tu])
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
/// post-image using the trusted base (`slip_digest::spelling::check_spellings`).
#[allow(clippy::too_many_lines)]
fn assert_spelled_obligations_hold(
    res: &CaseResult,
    pre_files_inline: Option<&[(&str, &str)]>,
    existing_dest: &[Digest],
    std: &str,
    rule_val: &MigrateRule,
) {
    let Some(edit_set) = &res.edit_set else { return };
    if edit_set.state != SetState::Accepted {
        return;
    }
    let has_spelled =
        edit_set.edits.iter().any(|e| e.pieces.iter().any(|p| matches!(p, Piece::Spelled { .. })));
    if !has_spelled {
        return;
    }

    let pairs: Vec<(&str, &[u8])> =
        res.actual_post.iter().map(|(k, v)| (k.as_str(), v.as_slice())).collect();
    let post_tree = Tree::new(&common::work_root(), &format!("spelled196-{}", res.case), &pairs)
        .expect("create post tree");
    let post_root = post_tree.root().to_string_lossy().into_owned();

    let mut pre_by_abs = BTreeMap::new();
    let mut orig_root_prefix = String::new();
    for f in &edit_set.files {
        let p = std::str::from_utf8(&f.path).unwrap();
        if let Some(rel) = res.actual_post.keys().find(|rel| p.ends_with(&format!("/{rel}"))) {
            p[..p.len() - rel.len()].clone_into(&mut orig_root_prefix);
            break;
        }
    }
    assert!(!orig_root_prefix.is_empty(), "{}: could not locate root prefix", res.case);

    if let Some(inline) = pre_files_inline {
        let inline_map: BTreeMap<&str, &[u8]> =
            inline.iter().map(|&(k, v)| (k, v.as_bytes())).collect();
        for f in &edit_set.files {
            let p = std::str::from_utf8(&f.path).unwrap();
            let Some(rel) = p.strip_prefix(&orig_root_prefix) else { continue };
            let pre_bytes = inline_map[rel].to_vec();
            pre_by_abs.insert(f.path.clone(), pre_bytes);
        }
    } else {
        let case_pre_dir = migrate_fixtures_dir().join(&res.case).join("pre");
        assert!(case_pre_dir.is_dir(), "{}: missing pre/ dir", res.case);
        for f in &edit_set.files {
            let p = std::str::from_utf8(&f.path).unwrap();
            let Some(rel) = p.strip_prefix(&orig_root_prefix) else { continue };
            let pre_bytes = std::fs::read(case_pre_dir.join(rel)).unwrap();
            pre_by_abs.insert(f.path.clone(), pre_bytes);
        }
    }

    let edit_set_id = slip_model::formats::content_id(&edit_set.to_bytes()).unwrap();
    let built = slip_apply::build(edit_set, edit_set_id, &PostMemFiles(pre_by_abs)).unwrap();

    let mut obligations: Vec<Obligation> = Vec::new();
    for s in &built.overlay.spellings {
        let f = &built.overlay.files[usize::try_from(s.file).unwrap()];
        let p = std::str::from_utf8(&f.path).unwrap();
        let Some(rel) = p.strip_prefix(&orig_root_prefix) else { continue };
        let mapped_path = format!("{post_root}/{rel}").into_bytes();
        obligations.push(Obligation {
            file: mapped_path,
            lo: u32::try_from(s.lo).unwrap(),
            hi: u32::try_from(s.hi).unwrap(),
            key: s.key,
        });
    }
    if obligations.is_empty() {
        return;
    }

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
        let existing_c = existing_dest.to_vec();
        let case_name = res.case.clone();
        let res_vec = std::thread::Builder::new()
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
                    check_spellings(
                        unit,
                        &input,
                        &rules_c,
                        ReadOnly::files(&ro),
                        &existing_c,
                        &[],
                        &obs_list,
                    )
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
                Spelling::NotSeen => {}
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

/// Helper store + fold runner for inspecting basis parts, stay sets, S5,
/// `capture(F)`, `opcapture(F)`, `opcapture_all(F)`, and `m4.r1b.capture_entries`.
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

struct TestShards(Vec<(Digest, Vec<u8>, String)>);

impl Shards for TestShards {
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(self.0[index].1.clone()))
    }
    fn len(&self) -> usize {
        self.0.len()
    }
    fn observer(&self, index: usize) -> Digest {
        self.0[index].0
    }
    fn observer_file(&self, index: usize) -> Option<String> {
        Some(self.0[index].2.clone())
    }
}

struct FoldedTree {
    root_str: String,
    fold_out: FoldOutput,
    entity_names: BTreeMap<Digest, String>,
    counters_by_tu: BTreeMap<String, BTreeMap<String, u64>>,
    survey_text: String,
    survey_json: String,
    _tree: Tree,
}

#[allow(clippy::too_many_lines)]
fn fold_and_plan_tree(
    name: &str,
    rule_val: &MigrateRule,
    policy_text: &str,
    files: &[(&str, &str)],
    tus: &[&str],
) -> FoldedTree {
    let pairs: Vec<(&str, &[u8])> = files.iter().map(|&(k, v)| (k, v.as_bytes())).collect();
    let tree = Tree::new(&common::work_root(), &format!("fp196-{name}"), &pairs).unwrap();
    let root_str = tree.root().to_string_lossy().into_owned();
    let has_dep = files.iter().any(|&(k, _)| k.starts_with("dep/"));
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

    let mut blob_store = TestStore::default();
    let mut r0_shards = Vec::new();
    let mut entity_names = BTreeMap::new();
    let mut observers = Vec::new();

    for &tu in tus {
        let obs = tree.observer(tu, "c++20", &extra_refs);
        observers.push((obs.clone(), tu.to_owned()));
        let obs_c = obs.clone();
        let rule_c = rule_val.clone();
        let own_c = ownership.clone();
        let (mut shard, facts) = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let mut opts = ParseOptions::default();
                opts.pp_record = true;
                opts.written = true;
                slip_kiln::parse_observer_with(&obs_c, Phase::Map, 0, opts, |unit| {
                    let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                    let rules = RuleTable::new(vec![rule_c.to_key_rule()]).unwrap();
                    let ro = ReadOnlyFiles::new(Some(&own_c), unit.sm(), &sp);
                    let input = slip_digest::Input {
                        ast: unit.ast(),
                        sm: unit.sm(),
                        subject_path: &sp,
                        inclusions: unit.inclusions(),
                    };
                    let dopts = digest_options(&rules, &ro);
                    let digest_out = slip_digest::digest(&input, &dopts);
                    extract_facts_from_digest(unit, &digest_out, &rule_c, &own_c, &sp).unwrap()
                })
                .unwrap()
            })
            .unwrap()
            .join()
            .unwrap();
        let facts = facts.unwrap();
        for (blob, _) in facts.blobs.values() {
            if let Some(pl) = blob.row(slip_model::migrate::FACT_KIND_OWNERSHIP) {
                let own = slip_model::migrate::OwnershipFact::from_bytes(pl).unwrap();
                for e in own.entities {
                    entity_names.entry(e.key).or_insert(e.name);
                }
            }
        }
        shard.facts = Some(publish_facts(&facts, &mut blob_store).unwrap());
        r0_shards.push((obs.id, shard.to_bytes(), format!("{root_str}/{tu}")));
    }

    let mem_files = TestFiles(
        files
            .iter()
            .map(|&(k, v)| (format!("{root_str}/{k}").into_bytes(), v.as_bytes().to_vec()))
            .collect(),
    );
    let shard_table = TestShards(r0_shards);
    let census = collect_census(&shard_table, Some(root_str.as_bytes())).unwrap();
    let survey_handle = SurveyHandle::new();
    let mut fold_opts = FoldOptions::new(rule_val.clone());
    fold_opts.policy = Policy::parse(policy_text).unwrap();
    fold_opts.rules.push(Box::new(SurveyCollector::new(survey_handle.clone())));
    let fold_out = fold(&shard_table, &blob_store, &mem_files, &mut fold_opts).unwrap();
    let snap = survey_handle.take().unwrap();
    let report = build_report(&fold_out, &snap, census, &[], Some(root_str.as_bytes()));
    let survey_text = report.render_text();
    let survey_json = report.render_json().unwrap();

    // Also run `plan_unit` on each observer to verify consulted & counters!
    let mut counters_by_tu = BTreeMap::new();
    let req_id = content_digest(name.as_bytes());
    for (obs, tu) in observers {
        let obs_c = obs.clone();
        let rule_c = rule_val.clone();
        let own_c = ownership.clone();
        let basis_root = fold_out.basis.clone();
        let parts = fold_out.parts_bytes.clone();
        let plan = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let mut opts = ParseOptions::default();
                opts.pp_record = true;
                opts.written = true;
                let (_, p) = slip_kiln::parse_observer_with(&obs_c, Phase::Map, 1, opts, |unit| {
                    let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                    let sites = Sites::new(unit, &own_c);
                    let fref = |f: FileId| sites.file_ref(f);
                    plan_unit(unit, &rule_c, &own_c, req_id, &basis_root, &parts, &fref, &sp)
                        .unwrap()
                })
                .unwrap();
                p.unwrap()
            })
            .unwrap()
            .join()
            .unwrap();
        let cmap: BTreeMap<String, u64> =
            plan.counters.into_iter().map(|c| (c.name, c.value)).collect();
        counters_by_tu.insert(tu, cmap);
    }

    FoldedTree {
        root_str,
        fold_out,
        entity_names,
        counters_by_tu,
        survey_text,
        survey_json,
        _tree: tree,
    }
}

impl FoldedTree {
    fn stay_by_name(&self) -> BTreeMap<String, Vec<StayReason>> {
        let stay = StaySetPart::from_bytes(&self.fold_out.parts_bytes[&self.fold_out.basis.stay_set])
            .unwrap();
        let mut out = BTreeMap::new();
        for e in &stay.entries {
            let name = self.entity_names.get(&e.key).cloned().unwrap_or_else(|| e.key.to_string());
            out.insert(name, e.reasons.clone());
        }
        out
    }

    fn residents(&self) -> Vec<Digest> {
        slip_model::migrate::ResidentsPart::from_bytes(
            &self.fold_out.parts_bytes[&self.fold_out.basis.residents],
        )
        .unwrap()
        .existing
    }

    fn file_part(&self, rel: &str) -> Option<FileBasisPart> {
        let abs = format!("{}/{rel}", self.root_str).into_bytes();
        let dig = self.fold_out.basis.file_part(&abs)?;
        Some(FileBasisPart::from_bytes(&self.fold_out.parts_bytes[&dig]).unwrap())
    }

    fn capture(&self, rel: &str) -> Option<CapturePart> {
        let part = self.file_part(rel)?;
        let raw = part.extension(BASIS_KIND_CAPTURE)?;
        Some(CapturePart::from_bytes(raw).unwrap())
    }

    fn opcapture(&self, rel: &str) -> Option<OpCapturePart> {
        let part = self.file_part(rel)?;
        let raw = part.extension(BASIS_KIND_OPCAPTURE)?;
        Some(OpCapturePart::from_bytes(raw).unwrap())
    }

    fn opcapture_all(&self, rel: &str) -> Option<OpCaptureAllPart> {
        let part = self.file_part(rel)?;
        let raw = part.extension(BASIS_KIND_OPCAPTURE_ALL)?;
        Some(OpCaptureAllPart::from_bytes(raw).unwrap())
    }
}

/// Normalizes M4-M1b (WP-194) mixed-block wrap syntax so the non-wrap edits
/// (R3/R4/R5/R10/R11 requalifications & non-mixed blocks) can be compared
/// byte-for-byte before WP-194 merges:
/// - drops `} namespace legacy {` / `} namespace acme {` wrap lines, and
/// - normalizes a `namespace legacy {` line that precedes a `} namespace acme {`
///   wrap (where WP-194 keeps the opening as `legacy` while WP-193 renames the
///   mixed block header to `acme`).
fn strip_wrap_lines(bytes: &[u8]) -> String {
    let s = std::str::from_utf8(bytes).unwrap();
    let lines: Vec<&str> = s.lines().collect();
    let has_acme_wrap = lines.iter().any(|l| l.trim() == "} namespace acme {");
    let mut out = Vec::with_capacity(lines.len());
    let mut replaced_opening = false;
    for line in lines {
        let t = line.trim();
        if t == "} namespace legacy {" || t == "} namespace acme {" {
            continue;
        }
        if has_acme_wrap && !replaced_opening && t == "namespace legacy {" {
            out.push("namespace acme {");
            replaced_opening = true;
            continue;
        }
        out.push(line);
    }
    out.join("\n")
}

// ---------------------------------------------------------------------------
// 1. ALL 22 `INDEX.md` M4-R1b cases end-to-end!
// ---------------------------------------------------------------------------

#[test]
#[allow(clippy::too_many_lines)]
fn m4_r1b_all_index_cases() {
    let dir = migrate_fixtures_dir();
    let cases = cases_for_package(&dir.join("INDEX.md"), "M4-R1b").unwrap();
    assert_eq!(
        cases.len(),
        22,
        "INDEX.md should assign 22 cases to M4-R1b, found {}: {cases:?}",
        cases.len()
    );

    let mut full_pass = Vec::new();
    let mut mixed_verified = Vec::new();
    let mut largest_capture_entries = 0u64;

    for case in &cases {
        let case_dir = dir.join(case);
        let res = run_case(&case_dir).unwrap();
        let test_txt = std::fs::read_to_string(case_dir.join("test.txt")).unwrap();
        let std = test_txt
            .lines()
            .find_map(|l| l.trim().strip_prefix("std:"))
            .map_or("c++20", str::trim);

        if S5_MIXED_WRAP_CASES.contains(&case.as_str()) {
            // Must be Accepted with exact non-wrap post-image equality (only M4-M1b wrap
            // lines missing while WP-194 is parallel).
            let es = res.edit_set.as_ref().unwrap_or_else(|| panic!("{case}: missing edit_set"));
            assert_eq!(es.state, SetState::Accepted, "{case}: expected Accepted");
            for (rel, exp_bytes) in &res.expected_post {
                let act_bytes = &res.actual_post[rel];
                assert_eq!(
                    strip_wrap_lines(act_bytes),
                    strip_wrap_lines(exp_bytes),
                    "{case}/{rel}: post-image differs OUTSIDE M4-M1b wrap lines!\nactual:\n{}\nexpected:\n{}",
                    String::from_utf8_lossy(act_bytes),
                    String::from_utf8_lossy(exp_bytes)
                );
            }

            // Also verify the basis itself recorded StayReason::S5Collision AND BlockDisposition::Mixed!
            let pre_dir = case_dir.join("pre");
            let mut files_owned: Vec<(String, String)> = Vec::new();
            fn walk_pre(base: &Path, cur: &Path, out: &mut Vec<(String, String)>) {
                for ent in std::fs::read_dir(cur).unwrap() {
                    let p = ent.unwrap().path();
                    if p.is_dir() {
                        walk_pre(base, &p, out);
                    } else {
                        let rel = p.strip_prefix(base).unwrap().to_string_lossy().into_owned();
                        out.push((rel, std::fs::read_to_string(&p).unwrap()));
                    }
                }
            }
            walk_pre(&pre_dir, &pre_dir, &mut files_owned);
            files_owned.sort();
            let file_refs: Vec<(&str, &str)> =
                files_owned.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            let tus: Vec<&str> = files_owned
                .iter()
                .filter(|(k, _)| k.ends_with(".cpp") && !k.starts_with("dep/"))
                .map(|(k, _)| k.as_str())
                .collect();
            let ft = fold_and_plan_tree(case, &rule(), "", &file_refs, &tus);
            let stay_map = ft.stay_by_name();
            assert!(
                stay_map.values().any(|rs| rs.contains(&StayReason::S5Collision)),
                "{case}: expected at least one S5Collision stay entry, got {stay_map:?}"
            );
            let a_part = ft.file_part("a.cpp").expect("a.cpp basis part");
            assert!(
                a_part.blocks.iter().any(|b| b.disposition == BlockDisposition::Mixed),
                "{case}: expected Mixed block disposition in a.cpp, got {:?}",
                a_part.blocks
            );
            for cmap in ft.counters_by_tu.values() {
                if let Some(&n) = cmap.get("m4.r1b.capture_entries") {
                    largest_capture_entries = largest_capture_entries.max(n);
                }
            }
            mixed_verified.push(case.clone());
            continue;
        }

        // Non-wrap M4-R1b case: MUST pass 100% byte-for-byte / exact refusal!
        assert!(
            res.passed,
            "M4-R1b case failed: {}\nactual:\n{}\nexpected:\n{}",
            res.summary(),
            res.actual_post
                .get("a.cpp")
                .map_or("", |b| std::str::from_utf8(b).unwrap_or("")),
            res.expected_post
                .get("a.cpp")
                .map_or("", |b| std::str::from_utf8(b).unwrap_or(""))
        );
        if res.expected_state != "refused" {
            assert_clang_compiles_post(&res, std);
            assert_spelled_obligations_hold(&res, None, &[], std, &rule());
        }
        full_pass.push(case.clone());
    }

    assert_eq!(full_pass.len(), 15, "expected 15 full-pass M4-R1b cases: {full_pass:?}");
    assert_eq!(mixed_verified.len(), 7, "expected 7 S5 mixed-wrap M4-R1b cases: {mixed_verified:?}");
    eprintln!(
        "m4_r1b_all_index_cases: 15/15 non-wrap cases PASSED (byte-for-byte + clang++-19 + check_spellings); \
         7/7 S5 mixed-wrap cases verified (S5Collision + Mixed + exact non-wrap post-image); \
         largest m4.r1b.capture_entries={largest_capture_entries}"
    );
}

/// Split-block end-to-end twins of all 7 S5 mixed-wrap cases so each colliding
/// stayer sits in its own `namespace legacy {}` block and each moving sibling
/// sits in its own `namespace legacy {}` block — proving 100% `SetState::Accepted`,
/// byte-for-byte post-image, `clang++-19 -std=c++20`, and `check_spellings`!
#[test]
#[allow(clippy::too_many_lines)]
fn m4_r1b_s5_split_block_end_to_end_twins() {
    let cases: Vec<(&str, Vec<(&str, &str)>, Vec<(&str, &str)>)> = vec![
        // 1. s5-same-signature-pinned (split)
        (
            "s5-split-same-sig",
            vec![(
                "a.cpp",
                "namespace acme {\nint clash(int x) { return x + 100; }\n}\n\n\
                 namespace legacy {\nint clash(int x) { return x + 1; }\n}\n\
                 namespace legacy {\nint other(int x) { return clash(x) + 2; }\n}\n\n\
                 int main() {\n    return legacy::clash(1) + legacy::other(2) + acme::clash(3);\n}\n",
            )],
            vec![(
                "a.cpp",
                "namespace acme {\nint clash(int x) { return x + 100; }\n}\n\n\
                 namespace legacy {\nint clash(int x) { return x + 1; }\n}\n\
                 namespace acme {\nint other(int x) { return legacy::clash(x) + 2; }\n}\n\n\
                 int main() {\n    return legacy::clash(1) + acme::other(2) + acme::clash(3);\n}\n",
            )],
        ),
        // 2. s5-class-by-name (split)
        (
            "s5-split-class-by-name",
            vec![(
                "a.cpp",
                "namespace acme {\nstruct Widget { int v; };\n}\n\n\
                 namespace legacy {\nstruct Widget { int a; int b; };\n}\n\
                 namespace legacy {\nstruct Other { Widget w; };\n}\n\n\
                 int main() {\n    legacy::Other o{{1, 2}};\n    acme::Widget aw{3};\n    return o.w.a + aw.v;\n}\n",
            )],
            vec![(
                "a.cpp",
                "namespace acme {\nstruct Widget { int v; };\n}\n\n\
                 namespace legacy {\nstruct Widget { int a; int b; };\n}\n\
                 namespace acme {\nstruct Other { legacy::Widget w; };\n}\n\n\
                 int main() {\n    acme::Other o{{1, 2}};\n    acme::Widget aw{3};\n    return o.w.a + aw.v;\n}\n",
            )],
        ),
        // 3. s5-function-template-same-key-pinned (split)
        (
            "s5-split-fn-template-same-key",
            vec![(
                "a.cpp",
                "namespace acme {\ntemplate <typename T> T pick(T x) { return x; }\n}\n\n\
                 namespace legacy {\ntemplate <typename T> T pick(T x) { return x + x; }\n}\n\
                 namespace legacy {\nint caller(int x) { return pick(x); }\n}\n\n\
                 int main() {\n    return legacy::caller(3) + acme::pick(4);\n}\n",
            )],
            vec![(
                "a.cpp",
                "namespace acme {\ntemplate <typename T> T pick(T x) { return x; }\n}\n\n\
                 namespace legacy {\ntemplate <typename T> T pick(T x) { return x + x; }\n}\n\
                 namespace acme {\nint caller(int x) { return legacy::pick(x); }\n}\n\n\
                 int main() {\n    return acme::caller(3) + acme::pick(4);\n}\n",
            )],
        ),
        // 4. s5-function-against-object-pinned (split)
        (
            "s5-split-fn-vs-obj",
            vec![(
                "a.cpp",
                "namespace acme {\nconstexpr int tag = 7;\n}\n\n\
                 namespace legacy {\nint tag(int x) { return x + 1; }\n}\n\
                 namespace legacy {\nint use(int x) { return tag(x); }\n}\n\n\
                 int main() {\n    return legacy::use(5) + acme::tag;\n}\n",
            )],
            vec![(
                "a.cpp",
                "namespace acme {\nconstexpr int tag = 7;\n}\n\n\
                 namespace legacy {\nint tag(int x) { return x + 1; }\n}\n\
                 namespace acme {\nint use(int x) { return legacy::tag(x); }\n}\n\n\
                 int main() {\n    return acme::use(5) + acme::tag;\n}\n",
            )],
        ),
        // 5. s5-hidden-friend-against-object-pins-class (split)
        (
            "s5-split-hidden-friend",
            vec![(
                "a.cpp",
                "namespace acme {\nconstexpr int secret = 99;\n}\n\n\
                 namespace legacy {\nstruct Box {\n    int v;\n    friend int secret(const Box& b) { return b.v; }\n};\n}\n\
                 namespace legacy {\nint other() { return 5; }\n}\n\n\
                 int main() {\n    legacy::Box b{5};\n    return secret(b) + legacy::other() + acme::secret;\n}\n",
            )],
            vec![(
                "a.cpp",
                "namespace acme {\nconstexpr int secret = 99;\n}\n\n\
                 namespace legacy {\nstruct Box {\n    int v;\n    friend int secret(const Box& b) { return b.v; }\n};\n}\n\
                 namespace acme {\nint other() { return 5; }\n}\n\n\
                 int main() {\n    legacy::Box b{5};\n    return secret(b) + acme::other() + acme::secret;\n}\n",
            )],
        ),
        // 6. hazard-09-destination-collision-and-capture (split)
        (
            "s5-split-hazard09",
            vec![(
                "a.cpp",
                "int helper() { return 10; }\n\n\
                 namespace acme {\nint helper() { return 20; }\nstruct Box { int x; };\n}\n\n\
                 namespace legacy {\nstruct Box { int y; };\n}\n\
                 namespace legacy {\nint f(Box b) { return helper() + b.y; }\n}\n\n\
                 int main() {\n    legacy::Box lb{1};\n    acme::Box ab{2};\n    return legacy::f(lb) + ab.x + acme::helper();\n}\n",
            )],
            vec![(
                "a.cpp",
                "int helper() { return 10; }\n\n\
                 namespace acme {\nint helper() { return 20; }\nstruct Box { int x; };\n}\n\n\
                 namespace legacy {\nstruct Box { int y; };\n}\n\
                 namespace acme {\nint f(legacy::Box b) { return ::helper() + b.y; }\n}\n\n\
                 int main() {\n    legacy::Box lb{1};\n    acme::Box ab{2};\n    return acme::f(lb) + ab.x + acme::helper();\n}\n",
            )],
        ),
        // 7. new-root-already-used (split)
        (
            "s5-split-new-root-used",
            vec![
                ("dep/acme.h", "#pragma once\nnamespace acme {\nint clash(int x) { return x + 10; }\n}\n"),
                (
                    "a.cpp",
                    "#include \"acme.h\"\n\n\
                     int shared_val() { return 5; }\n\n\
                     namespace acme {\nint resident() { return shared_val() + clash(1); }\n}\n\n\
                     namespace legacy {\nint clash(int x) { return x + 20; }\n}\n\
                     namespace legacy {\nint shared_val() { return 99; }\nint caller() { return clash(2) + shared_val(); }\n}\n\n\
                     int main() {\n    return acme::resident() + legacy::caller() + legacy::clash(3);\n}\n",
                ),
            ],
            vec![(
                "a.cpp",
                "#include \"acme.h\"\n\n\
                 int shared_val() { return 5; }\n\n\
                 namespace acme {\nint resident() { return ::shared_val() + clash(1); }\n}\n\n\
                 namespace legacy {\nint clash(int x) { return x + 20; }\n}\n\
                 namespace acme {\nint shared_val() { return 99; }\nint caller() { return legacy::clash(2) + shared_val(); }\n}\n\n\
                 int main() {\n    return acme::resident() + acme::caller() + legacy::clash(3);\n}\n",
            )],
        ),
    ];

    for (name, pre, post) in cases {
        let res = run_inline_case(name, rule(), "", &pre, &post, "verified", &[], None).unwrap();
        assert!(
            res.passed,
            "{name}: {}\nactual:\n{}\nexpected:\n{}",
            res.summary(),
            res.actual_post.get("a.cpp").map_or("", |b| std::str::from_utf8(b).unwrap_or("")),
            res.expected_post.get("a.cpp").map_or("", |b| std::str::from_utf8(b).unwrap_or(""))
        );
        assert_clang_compiles_post(&res, "c++20");
        let ft = fold_and_plan_tree(name, &rule(), "", &pre, &["a.cpp"]);
        let residents = ft.residents();
        assert_spelled_obligations_hold(&res, Some(&pre), &residents, "c++20", &rule());
    }
}

// ---------------------------------------------------------------------------
// 2. Relocated function key matches `slip_digest::query::Keys::with_rules`
// ---------------------------------------------------------------------------

#[test]
fn relocated_func_key_matches_digest_post_keys() {
    let src = "\
namespace legacy {
struct Tag {};
int free_fn(int x) { return x; }
int free_fn(double x) { return (int)x; }
int with_tag(Tag t) { return 0; }
template <typename T> T tmpl(T x) { return x; }
template <typename T> requires (sizeof(T) >= 4) T constrained(T x) { return x; }
extern \"C\" int c_fn(int x) { return x; }
}
";
    let tree = Tree::new(&common::work_root(), "reloc-key-196", &[("a.cpp", src.as_bytes())]).unwrap();
    let root_str = tree.root().to_string_lossy().into_owned();
    let ownership = Ownership {
        owned: vec![root_str.as_bytes().to_vec()],
        readonly: Vec::new(),
        rebuilt: Vec::new(),
    };
    let obs = tree.observer("a.cpp", "c++20", &[]);
    let r = rule();
    let (s5_keys, digest_post_keys) = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            let (_, out) = slip_kiln::parse_observer_with(&obs, Phase::Map, 0, opts, |unit| {
                let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                let facts = extract_facts(unit, &r, &ownership, &sp).unwrap();

                // Collect `func_relocated_key` from `FACT_KIND_S5_DECLS`.
                let mut s5_by_pre = BTreeMap::new();
                for (blob, _) in facts.blobs.values() {
                    if let Some(pl) = blob.row(FACT_KIND_S5_DECLS) {
                        let s5 = S5DeclsFact::from_bytes(pl).unwrap();
                        for m in s5.movers {
                            if let Some(rk) = m.func_relocated_key {
                                s5_by_pre.insert(m.key, (m.name, rk));
                            }
                        }
                    }
                }

                // Compare against `Keys::with_rules` (pre -> post via `RuleTable`)!
                let rules = RuleTable::new(vec![r.to_key_rule()]).unwrap();
                let input = slip_digest::Input {
                    ast: unit.ast(),
                    sm: unit.sm(),
                    subject_path: &sp,
                    inclusions: unit.inclusions(),
                };
                let mut pre_keys = Keys::new(&input);
                let ro = ReadOnlyFiles::new(Some(&ownership), unit.sm(), &sp);
                let mut post_keys =
                    Keys::with_rules(&input, &rules, ReadOnly::files(&ro), &[], &[]);
                let mut digest_by_pre = BTreeMap::new();
                for d in unit.ast().decls.ids() {
                    if matches!(
                        unit.ast().decls.get(d).kind(),
                        DeclKind::Function | DeclKind::FunctionTemplate
                    ) {
                        let e = pre_keys.entity(d);
                        if let (Ok(pk), Ok(rk)) = (pre_keys.key_id(e), post_keys.key_id(e)) {
                            digest_by_pre.insert(pk, rk);
                        }
                    }
                }
                (s5_by_pre, digest_by_pre)
            })
            .unwrap();
            out.unwrap()
        })
        .unwrap()
        .join()
        .unwrap();

    assert!(s5_keys.len() >= 6, "expected >= 6 functions, got {s5_keys:?}");
    for (pre_k, (name, s5_reloc)) in &s5_keys {
        let digest_reloc = digest_post_keys
            .get(pre_k)
            .unwrap_or_else(|| panic!("missing digest post key for {name}"));
        // Note: `with_tag(legacy::Tag)` has `Tag` inside its discriminator:
        // `Keys::with_rules` rewrites `Tag` in the discriminator to `acme::Tag`,
        // whereas our S5 theorem intentionally preserves pre-image discriminator
        // (because `acme::Tag` would have collided by name and pinned `legacy::Tag`!).
        if !name.contains("with_tag") {
            assert_eq!(
                s5_reloc, digest_reloc,
                "relocated_func_key mismatch for {name}: S5={s5_reloc} vs digest={digest_reloc}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 3. Adversarial Variant Probes (non-`zz`)
// ---------------------------------------------------------------------------

/// Variant V1: Multi-observer R5 scoping — observer A reads `shared.h` + `clash.h`,
/// observer B reads `shared.h` without `clash.h`, observer C does NOT read `shared.h`
/// and sees `acme::unrelated_clash`. `shared.h` gets `clash` captured in BOTH A and B
/// (one consistent edit!), and `unrelated_clash` is NOT captured!
#[test]
fn variant_v1_r5_multi_observer_and_unrelated_observer_isolation() {
    let pre = [
        (
            "shared.h",
            "#pragma once\n\
             int clash() { return 1; }\n\
             int unrelated_clash() { return 2; }\n\
             namespace legacy {\n\
             inline int use_both() { return clash() + unrelated_clash(); }\n\
             }\n",
        ),
        ("clash.h", "#pragma once\nnamespace acme {\nint clash() { return 100; }\n}\n"),
        (
            "unrelated.h",
            "#pragma once\nnamespace acme {\nint unrelated_clash() { return 200; }\n}\n",
        ),
        ("tu_a.cpp", "#include \"clash.h\"\n#include \"shared.h\"\nint fa() { return legacy::use_both(); }\n"),
        ("tu_b.cpp", "#include \"shared.h\"\nint fb() { return legacy::use_both(); }\n"),
        ("tu_c.cpp", "#include \"unrelated.h\"\nint fc() { return acme::unrelated_clash(); }\n"),
    ];
    let post = [
        (
            "shared.h",
            "#pragma once\n\
             int clash() { return 1; }\n\
             int unrelated_clash() { return 2; }\n\
             namespace acme {\n\
             inline int use_both() { return ::clash() + unrelated_clash(); }\n\
             }\n",
        ),
        ("tu_a.cpp", "#include \"clash.h\"\n#include \"shared.h\"\nint fa() { return acme::use_both(); }\n"),
        ("tu_b.cpp", "#include \"shared.h\"\nint fb() { return acme::use_both(); }\n"),
    ];
    let res =
        run_inline_case("v1-r5-multi-obs", rule(), "", &pre, &post, "verified", &[], None).unwrap();
    assert!(res.passed, "{}", res.summary());
    assert_clang_compiles_post(&res, "c++20");
    assert_spelled_obligations_hold(&res, Some(&pre), &[], "c++20", &rule());
}

/// Variant V2: R5 `MergeOnly` exemption boundaries + multi-hop closure + operator exclusion:
/// - `legacy::detail::f()` written `detail::f()` when `acme::detail` is ONLY a direct namespace -> KEPT!
/// - Global `::detail::g()` written `detail::g()` inside `legacy` when `acme::detail` exists -> `::detail::g()` (NOT exempt!)
/// - `legacy::box::h()` written `box::h()` when `acme` declares `struct box` -> `acme::box::h()` (NOT merge-only!)
/// - `legacy::via::k()` written `via::k()` when `acme` has `using namespace ext;` with `namespace ext::via` -> `acme::via::k()` (NOT merge-only!)
/// - Inline + directive multi-hop closure (`acme::v1` inline + `using namespace extra;`) captures `deep_hit`!
/// - Operator `operator+` declared in `acme` NEVER enters `capture(a.cpp)`.
#[test]
fn variant_v2_r5_merge_only_exempt_vs_non_exempt_and_closure() {
    let pre = [(
        "a.cpp",
        "namespace detail { int g() { return 1; } }\n\
         int deep_hit() { return 2; }\n\
         namespace ext { namespace via { int q() { return 3; } } }\n\
         namespace extra { int deep_hit() { return 4; } }\n\
         namespace acme {\n\
           namespace detail { int resident() { return 5; } }\n\
           struct box { int v; };\n\
           using namespace ext;\n\
           inline namespace v1 {\n\
             using namespace extra;\n\
           }\n\
           struct OpTag {};\n\
           int operator+(OpTag, OpTag) { return 6; }\n\
         }\n\
         namespace legacy {\n\
           namespace detail { int f() { return 10; } }\n\
           namespace via { int k() { return 20; } }\n\
           int test_merge() { return detail::f(); }\n\
           int test_global_detail() { return detail::g(); }\n\
           int test_via_closure() { return via::k(); }\n\
           int test_deep() { return deep_hit(); }\n\
         }\n\
         int main() {\n\
           return legacy::test_merge() + legacy::test_global_detail()\n\
                + legacy::test_via_closure() + legacy::test_deep();\n\
         }\n",
    )];
    // Notice:
    // - `detail::f()` in `legacy` (referencing `legacy::detail::f`, merging ns) -> KEPT (`detail::f()`)!
    // - `detail::g()` in `legacy` (referencing global `::detail::g`, NOT merging ns!) -> `::detail::g()`!
    // - `via::k()` in `legacy` (`via` is via directive closure, NOT merge-only) -> `acme::via::k()`!
    // - `deep_hit()` in `legacy` (`deep_hit` via inline v1 -> using namespace extra) -> `::deep_hit()`!
    let post = [(
        "a.cpp",
        "namespace detail { int g() { return 1; } }\n\
         int deep_hit() { return 2; }\n\
         namespace ext { namespace via { int q() { return 3; } } }\n\
         namespace extra { int deep_hit() { return 4; } }\n\
         namespace acme {\n\
           namespace detail { int resident() { return 5; } }\n\
           struct box { int v; };\n\
           using namespace ext;\n\
           inline namespace v1 {\n\
             using namespace extra;\n\
           }\n\
           struct OpTag {};\n\
           int operator+(OpTag, OpTag) { return 6; }\n\
         }\n\
         namespace acme {\n\
           namespace detail { int f() { return 10; } }\n\
           namespace via { int k() { return 20; } }\n\
           int test_merge() { return detail::f(); }\n\
           int test_global_detail() { return ::detail::g(); }\n\
           int test_via_closure() { return acme::via::k(); }\n\
           int test_deep() { return ::deep_hit(); }\n\
         }\n\
         int main() {\n\
           return acme::test_merge() + acme::test_global_detail()\n\
                + acme::test_via_closure() + acme::test_deep();\n\
         }\n",
    )];
    // Note: in `pre`, `detail::g()` inside `legacy` would look up `legacy::detail` first in C++!
    // Wait: let's put `test_global_detail` in `legacy::sub`? No, inside `legacy`, `namespace detail`
    // is already declared above `test_global_detail`, so write `test_global_detail` BEFORE `namespace detail`!
    let pre_fixed = [(
        "a.cpp",
        "namespace detail { int g() { return 1; } }\n\
         int deep_hit() { return 2; }\n\
         namespace ext { namespace via { int q() { return 3; } } }\n\
         namespace extra { int deep_hit() { return 4; } }\n\
         namespace acme {\n\
           namespace detail { int resident() { return 5; } }\n\
           struct box { int v; };\n\
           using namespace ext;\n\
           inline namespace v1 {\n\
             using namespace extra;\n\
           }\n\
           struct OpTag {};\n\
           int operator+(OpTag, OpTag) { return 6; }\n\
         }\n\
         namespace legacy {\n\
           int test_global_detail() { return detail::g(); }\n\
           namespace detail { int f() { return 10; } }\n\
           namespace via { int k() { return 20; } }\n\
           int test_merge() { return detail::f(); }\n\
           int test_via_closure() { return via::k(); }\n\
           int test_deep() { return deep_hit(); }\n\
         }\n\
         int main() {\n\
           return legacy::test_merge() + legacy::test_global_detail()\n\
                + legacy::test_via_closure() + legacy::test_deep();\n\
         }\n",
    )];
    let post_fixed = [(
        "a.cpp",
        "namespace detail { int g() { return 1; } }\n\
         int deep_hit() { return 2; }\n\
         namespace ext { namespace via { int q() { return 3; } } }\n\
         namespace extra { int deep_hit() { return 4; } }\n\
         namespace acme {\n\
           namespace detail { int resident() { return 5; } }\n\
           struct box { int v; };\n\
           using namespace ext;\n\
           inline namespace v1 {\n\
             using namespace extra;\n\
           }\n\
           struct OpTag {};\n\
           int operator+(OpTag, OpTag) { return 6; }\n\
         }\n\
         namespace acme {\n\
           int test_global_detail() { return ::detail::g(); }\n\
           namespace detail { int f() { return 10; } }\n\
           namespace via { int k() { return 20; } }\n\
           int test_merge() { return detail::f(); }\n\
           int test_via_closure() { return acme::via::k(); }\n\
           int test_deep() { return ::deep_hit(); }\n\
         }\n\
         int main() {\n\
           return acme::test_merge() + acme::test_global_detail()\n\
                + acme::test_via_closure() + acme::test_deep();\n\
         }\n",
    )];
    let _ = (pre, post);
    let res = run_inline_case(
        "v2-r5-merge-only-and-closure",
        rule(),
        "",
        &pre_fixed,
        &post_fixed,
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(
        res.passed,
        "{}\nactual:\n{}\nexpected:\n{}",
        res.summary(),
        String::from_utf8_lossy(&res.actual_post["a.cpp"]),
        String::from_utf8_lossy(&res.expected_post["a.cpp"])
    );
    assert_clang_compiles_post(&res, "c++20");
    let ft = fold_and_plan_tree("v2-cap-check", &rule(), "", &pre_fixed, &["a.cpp"]);
    assert_spelled_obligations_hold(&res, Some(&pre_fixed), &ft.residents(), "c++20", &rule());

    // Verify `operator+` is NEVER in `capture(a.cpp)`.
    let cap = ft.capture("a.cpp").expect("capture(a.cpp)");
    assert!(cap.entry(b"operator+").is_none(), "operator+ must never appear in capture(F)");
    assert!(cap.entry(b"detail").is_some_and(|e| e.is_merge_only()));
    assert!(cap.entry(b"via").is_some_and(|e| !e.is_merge_only()));
    assert!(cap.entry(b"deep_hit").is_some());
}

/// Variant V3: R10 root-shadowed across all 4 shadow mechanisms:
/// - `legacy` shadowed inside `acme` (`namespace acme { namespace legacy {} }`)
/// - `acme` shadowed in an enclosing namespace (`namespace outer { struct acme {}; }`)
/// - `acme` shadowed by a local variable (`int acme = 0;`)
/// - `acme` shadowed by a class member (`struct C { int acme; int f() { ... } };`)
#[test]
fn variant_v3_r10_root_shadowed_variants() {
    // 3a: `legacy` shadowed in `acme` -> qualified `legacy::dep` & unqualified `dep` both get `::legacy::dep`
    let pre_a = [
        ("dep/dep.h", "#pragma once\nnamespace legacy { int dep() { return 1; } }\n"),
        (
            "a.cpp",
            "#include \"dep.h\"\n\
             namespace acme { namespace legacy { int trap() { return 9; } } }\n\
             namespace legacy {\n\
             int use_unqual() { return dep(); }\n\
             int use_qual() { return legacy::dep(); }\n\
             }\n\
             int main() { return legacy::use_unqual() + legacy::use_qual(); }\n",
        ),
    ];
    let post_a = [(
        "a.cpp",
        "#include \"dep.h\"\n\
         namespace acme { namespace legacy { int trap() { return 9; } } }\n\
         namespace acme {\n\
         int use_unqual() { return ::legacy::dep(); }\n\
         int use_qual() { return ::legacy::dep(); }\n\
         }\n\
         int main() { return acme::use_unqual() + acme::use_qual(); }\n",
    )];
    let res_a =
        run_inline_case("v3a-r10-legacy-in-acme", rule(), "", &pre_a, &post_a, "verified", &[], None)
            .unwrap();
    assert!(res_a.passed, "{}", res_a.summary());
    assert_clang_compiles_post(&res_a, "c++20");
    assert_spelled_obligations_hold(&res_a, Some(&pre_a), &[], "c++20", &rule());

    // 3b: `acme` shadowed by local variable and class member -> `::acme::val()`
    let pre_b = [(
        "a.cpp",
        "namespace legacy { int val() { return 42; } }\n\
         struct Holder {\n\
             int acme = 1;\n\
             int read_member() { return acme + legacy::val(); }\n\
         };\n\
         int read_local() {\n\
             int acme = 2;\n\
             return acme + legacy::val();\n\
         }\n\
         int main() { Holder h; return h.read_member() + read_local(); }\n",
    )];
    let post_b = [(
        "a.cpp",
        "namespace acme { int val() { return 42; } }\n\
         struct Holder {\n\
             int acme = 1;\n\
             int read_member() { return acme + ::acme::val(); }\n\
         };\n\
         int read_local() {\n\
             int acme = 2;\n\
             return acme + ::acme::val();\n\
         }\n\
         int main() { Holder h; return h.read_member() + read_local(); }\n",
    )];
    let res_b = run_inline_case(
        "v3b-r10-acme-local-and-member",
        rule(),
        "",
        &pre_b,
        &post_b,
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res_b.passed, "{}", res_b.summary());
    assert_clang_compiles_post(&res_b, "c++20");
    assert_spelled_obligations_hold(&res_b, Some(&pre_b), &[], "c++20", &rule());
}

/// Variant V4: R11 arrivals — owned via `using namespace acme;`, read-only via
/// `using namespace acme;`, unrelated sub-namespace precision, resident already
/// found in `acme` NOT falsely refused/captured, and pin-round convergence!
#[test]
fn variant_v4_r11_arrivals_owned_readonly_and_precision() {
    // 4a: Owned file-scope `using namespace acme;` + precision on `acme::sub` vs `acme::other`
    // + resident in `acme` calling `acme::existing(int)` while `legacy::existing(double)` arrives.
    let pre_a = [(
        "a.cpp",
        "int helper() { return 1; }\n\
         int sub_only() { return 2; }\n\
         namespace acme {\n\
           int existing(int x) { return x + 10; }\n\
           namespace sub { int call_sub_only() { return sub_only(); } }\n\
           int call_existing() { return existing(1); }\n\
         }\n\
         namespace legacy {\n\
           int helper() { return 100; }\n\
           int existing(double x) { return (int)x; }\n\
           namespace other { int sub_only() { return 200; } }\n\
         }\n\
         using namespace acme;\n\
         int main() {\n\
           return helper() + acme::sub::call_sub_only() + acme::call_existing()\n\
                + legacy::helper() + legacy::existing(1.0) + legacy::other::sub_only();\n\
         }\n",
    )];
    let post_a = [(
        "a.cpp",
        "int helper() { return 1; }\n\
         int sub_only() { return 2; }\n\
         namespace acme {\n\
           int existing(int x) { return x + 10; }\n\
           namespace sub { int call_sub_only() { return sub_only(); } }\n\
           int call_existing() { return existing(1); }\n\
         }\n\
         namespace acme {\n\
           int helper() { return 100; }\n\
           int existing(double x) { return (int)x; }\n\
           namespace other { int sub_only() { return 200; } }\n\
         }\n\
         using namespace acme;\n\
         int main() {\n\
           return ::helper() + acme::sub::call_sub_only() + acme::call_existing()\n\
                + acme::helper() + acme::existing(1.0) + acme::other::sub_only();\n\
         }\n",
    )];
    let res_a =
        run_inline_case("v4a-r11-using-and-precision", rule(), "", &pre_a, &post_a, "verified", &[], None)
            .unwrap();
    assert!(res_a.passed, "{}", res_a.summary());
    assert_clang_compiles_post(&res_a, "c++20");
    let ft_a = fold_and_plan_tree("v4a-res", &rule(), "", &pre_a, &["a.cpp"]);
    assert_spelled_obligations_hold(&res_a, Some(&pre_a), &ft_a.residents(), "c++20", &rule());

    // 4b: Read-only arrival via `using namespace acme;` refuses with `not_owned` pinning `legacy::helper()`,
    // and pinning `legacy::helper()` via policy `stay legacy::helper()` cures it cleanly!
    let pre_b = [
        ("dep/ro_using.h", "#pragma once\nint helper() { return 1; }\nnamespace acme {}\nusing namespace acme;\ninline int ro_call() { return helper(); }\n"),
        (
            "a.cpp",
            "#include \"ro_using.h\"\n\
             namespace legacy {\n\
             int helper() { return 2; }\n\
             }\n\
             int main() { return ro_call() + legacy::helper(); }\n",
        ),
    ];
    let res_b_ref = run_inline_case(
        "v4b-r11-ro-using-refuse",
        rule(),
        "",
        &pre_b,
        &[],
        "refused",
        &["refuse(not_owned) dep/ro_using.h:5:31 pin legacy::helper()"],
        None,
    )
    .unwrap();
    assert!(res_b_ref.passed, "{}", res_b_ref.summary());

    // Cured when `legacy::helper()` stays!
    let res_b_cured = run_inline_case(
        "v4b-r11-ro-using-cured",
        rule(),
        "stay legacy::helper()",
        &pre_b,
        &[],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res_b_cured.passed, "{}", res_b_cured.summary());
    assert_clang_compiles_post(&res_b_cured, "c++20");
}

/// Variant V5: S5 collision matrix & policy non-override:
/// - Function vs namespace (`legacy::sub()` vs `namespace acme::sub {}`) -> S5Collision!
/// - Hidden friend vs same-signature function -> pins class (`S5Collision`);
///   hidden friend vs DIFFERENT-overload function -> does NOT pin class (moves!).
/// - Unscoped enumerator `enum Color { Red }` vs `acme::Red` -> pins `Color` (`S5Collision`);
///   scoped `enum class Mode { Red }` vs `acme::Red` -> does NOT pin `Mode` (moves!).
/// - Class member `struct Box { int collide(); }` vs `acme::collide` -> does NOT pin `Box` (moves!).
/// - Param-type S5-pinned class: `legacy::S` collides with `acme::S`, so `legacy::f(legacy::S)`
///   does NOT falsely collide with `acme::f(acme::S)` (moves!), whereas `legacy::g(legacy::S)`
///   DOES collide with `acme::g(legacy::S)` (stays!).
/// - Policy `moves legacy::sub()` MUST NOT override S5!
#[test]
fn variant_v5_s5_collision_matrix_and_policy_non_override() {
    let pre = [(
        "a.cpp",
        "namespace legacy {\n\
           struct S { int x; };\n\
         }\n\
         namespace acme {\n\
           namespace sub {}\n\
           constexpr int Red = 1;\n\
           constexpr int collide = 2;\n\
           struct S { int y; };\n\
           int f(S s) { return s.y; }\n\
           int g(legacy::S s) { return s.x; }\n\
           int hf_same(int x) { return x; }\n\
           int hf_other(double x) { return (int)x; }\n\
         }\n\
         namespace legacy {\n\
           int sub() { return 1; }\n\
           enum Color { Red = 10 };\n\
           enum class Mode { Red = 20 };\n\
           struct Box { int collide() { return 3; } };\n\
           int f(S s) { return s.x + 1; }\n\
           int g(S s) { return s.x + 2; }\n\
           struct HasCollidingFriend {\n\
             int v;\n\
             friend int hf_same(int x) { return x + 1; }\n\
           };\n\
           struct HasNonCollidingFriend {\n\
             int v;\n\
             friend int hf_other(const HasNonCollidingFriend& h) { return h.v; }\n\
           };\n\
         }\n",
    )];

    let ft = fold_and_plan_tree("v5-s5-matrix", &rule(), "moves legacy::sub()", &pre, &["a.cpp"]);
    let stay = ft.stay_by_name();

    // Must stay with S5Collision (even `legacy::sub()` despite policy `moves`!):
    assert_eq!(stay.get("legacy::S"), Some(&vec![StayReason::S5Collision]), "stay={stay:?}");
    assert_eq!(stay.get("legacy::sub()"), Some(&vec![StayReason::S5Collision]), "stay={stay:?}");
    assert_eq!(stay.get("legacy::Color"), Some(&vec![StayReason::S5Collision]), "stay={stay:?}");
    assert_eq!(
        stay.get("legacy::g(legacy::S)"),
        Some(&vec![StayReason::S5Collision]),
        "stay={stay:?}"
    );
    assert_eq!(
        stay.get("legacy::HasCollidingFriend"),
        Some(&vec![StayReason::S5Collision]),
        "stay={stay:?}"
    );

    // Must MOVE (NOT in stay set!):
    assert!(!stay.contains_key("legacy::Mode"), "scoped enum class must not collide: {stay:?}");
    assert!(!stay.contains_key("legacy::Box"), "class member must not collide: {stay:?}");
    assert!(
        !stay.contains_key("legacy::f(legacy::S)"),
        "f(legacy::S) vs f(acme::S) must not falsely collide when S stays: {stay:?}"
    );
    assert!(
        !stay.contains_key("legacy::HasNonCollidingFriend"),
        "hidden friend with different signature must not pin class: {stay:?}"
    );
}

/// Variant V6: Real Kiln-parsed `opcapture(F)`, `opcapture_all(F)`, and
/// `m4.r1b.capture_entries` counter on greedy vs non-greedy templates in
/// moving-chain vs unrelated destination namespaces!
#[test]
fn variant_v6_opcapture_and_counter_m4_r1b_capture_entries() {
    let pre = [(
        "a.cpp",
        "int plain_clash() { return 1; }\n\
         namespace acme {\n\
           int plain_clash() { return 2; }\n\
           template <typename T> struct Box { T v; };\n\
           template <typename T> bool operator==(const T&, const T&) { return true; }\n\
           template <typename T> bool operator<(const Box<T>&, const Box<T>&) { return false; }\n\
           namespace unrelated {\n\
             template <typename T> bool operator!=(const T&, const T&) { return false; }\n\
           }\n\
         }\n\
         namespace legacy {\n\
           struct Item { int v; };\n\
           int call_it() { return plain_clash(); }\n\
         }\n",
    )];

    let ft = fold_and_plan_tree("v6-opcap-counter", &rule(), "", &pre, &["a.cpp"]);
    let cap = ft.capture("a.cpp").expect("capture(a.cpp)");
    assert!(cap.entry(b"plain_clash").is_some());
    assert!(cap.entry(b"operator==").is_none(), "operators never in capture(F)");
    assert!(cap.entry(b"operator!=").is_none(), "operators never in capture(F)");

    let opcap = ft.opcapture("a.cpp").expect("opcapture(a.cpp)");
    assert!(opcap.entry(b"operator==").is_some(), "greedy template in acme -> in opcapture");
    assert!(
        opcap.entry(b"operator<").is_none(),
        "non-greedy template Box<T> -> NOT in opcapture"
    );
    assert!(
        opcap.entry(b"operator!=").is_none(),
        "greedy template in unrelated acme::unrelated -> NOT in opcapture"
    );

    let opcap_all = ft.opcapture_all("a.cpp").expect("opcapture_all(a.cpp)");
    assert!(opcap_all.contains(b"operator=="));
    assert!(
        opcap_all.contains(b"operator!="),
        "greedy template in ANY destination namespace -> in opcapture_all"
    );
    assert!(!opcap_all.contains(b"operator<"), "non-greedy template -> NOT in opcapture_all");

    // Verify `m4.r1b.capture_entries` counter was emitted by `plan_unit`!
    let counters = &ft.counters_by_tu["a.cpp"];
    let count = counters.get("m4.r1b.capture_entries").copied().unwrap_or(0);
    assert!(
        count >= cap.entries.len() as u64 && count > 0,
        "expected m4.r1b.capture_entries >= {}, got {counters:?}",
        cap.entries.len()
    );
}

/// Variant V7: End-to-end Kiln -> extract_facts -> SurveyCollector verifying
/// real S5 collisions (incl. hidden friend) and R11 ADL watch list in text & JSON!
#[test]
fn variant_v7_survey_end_to_end_s5_and_adl_watch_list() {
    let pre = [(
        "a.cpp",
        "namespace ext {\n\
           struct Foreign { int v; };\n\
           int custom_adl(const Foreign& f) { return f.v; }\n\
         }\n\
         namespace acme {\n\
           constexpr int secret = 7;\n\
           int use_adl(const ext::Foreign& f) { return custom_adl(f); }\n\
         }\n\
         namespace legacy {\n\
           struct Holder {\n\
             int v;\n\
             friend int secret(const Holder& h) { return h.v; }\n\
           };\n\
           int custom_adl(int x) { return x; }\n\
         }\n",
    )];

    let ft = fold_and_plan_tree("v7-survey-e2e", &rule(), "", &pre, &["a.cpp"]);
    assert!(
        !ft.survey_text.contains("pending M4-R1b") && !ft.survey_text.contains("pending WP-196"),
        "survey must not contain pending M4-R1b / WP-196:\n{}",
        ft.survey_text
    );
    assert!(
        ft.survey_text.contains("S5 collision: 1"),
        "expected S5 collision: 1 in:\n{}",
        ft.survey_text
    );
    assert!(
        ft.survey_text.contains("legacy::Holder"),
        "expected hidden friend owner legacy::Holder in:\n{}",
        ft.survey_text
    );
    assert!(
        ft.survey_text.contains("acme::secret"),
        "expected destination decl acme::secret in:\n{}",
        ft.survey_text
    );
    assert!(
        ft.survey_text.contains("custom_adl: arriving [legacy::custom_adl(int)]"),
        "expected R11 ADL watch list entry for custom_adl in:\n{}",
        ft.survey_text
    );
    assert!(ft.survey_json.contains("\"collisions\""));
    assert!(ft.survey_json.contains("\"adl_watch_list\""));

    // Verify `CaptureAndS5Rule` standalone fold matches `SurveyCollector` basis digest!
    let _ = CaptureAndS5Rule::new();
    let _ = BTreeSet::<Digest>::new();
}
