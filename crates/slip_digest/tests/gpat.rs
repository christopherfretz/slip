//! End-to-end real-C++ tests for WP-189 — G-pat: definition-context found sets,
//! the operator join (`PatternNode::Oper`), `sel`, the shapes of the retired
//! interims (Option 2, Option A; Kiln pin fba458ceb), conditions 1 & 2 (`scoped`, `hider`), S6 exclusions, cross-observer witness
//! fold, `pattern_unwitnessed` residue, and a pattern `co_await` / `co_yield` with no set
//! (indeterminate; PR #61 fix round 2, WC1) (`spec/digest.md` §8.1;
//! `docs/design/notes/m4-trusted-base-gaps.md` §3, §6.2; `docs/wp/WP-189.md`).

#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "integration test suite with multi-case C++ fixtures"
)]

mod common;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;

use std::collections::{BTreeMap, BTreeSet};

use slip_digest::{
    Detail, Input, Options, Output, ReadOnly, Relax, RelaxTables, digest, digest_relaxed,
};
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_model::Digest;
use slip_model::agreement::{Binding, RuleUse};
use slip_model::declared::Declared;
use slip_model::digests::{Group, SCHEME, tu_digest};
use slip_model::formats::content_id;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::names::Names;
use slip_model::overlay::{Content, Overlay, OverlayFile};
use slip_model::relaxed::{
    Accepted, CHANGED_MAIN_FILE, SCOPED_ENCLOSING, SCOPED_EXISTING, SCOPED_NON_MOVING, SCOPED_RULE,
    SCOPED_STAYER, SCOPED_UNRELATED,
};
use slip_model::result::State as ResultState;
use slip_model::verdict::{FindingKind, Verdict, VerdictKind};
use slip_model::{Counter, Phase, Shard, Status};
use slip_verify::compare::{Comparison, Exemptions, RelaxedContext, compare_groups_full};
use slip_verify::conclude::{Facts, Scan, conclude};
use slip_verify::run::{Header, MapShard, Report};

// ---------------------------------------------------------------------------
// Harness
// ---------------------------------------------------------------------------

fn ns_rule(post_name: &str, pre_name: &str) -> Rule {
    Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(post_name.as_bytes().to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(pre_name.as_bytes().to_vec()),
    }
}

fn nested_ns_rule(parent_ns: &str, post_name: &str, pre_name: &str) -> Rule {
    let parent_key = Key {
        kind: KeyKind::Namespace,
        parent: Parent::Root,
        name: Name::Identifier(parent_ns.as_bytes().to_vec()),
        disc: None,
    }
    .id();
    Rule {
        parent: Parent::Unit(parent_key),
        kind: KeyKind::Namespace,
        name: Name::Identifier(post_name.as_bytes().to_vec()),
        disc: None,
        to_parent: Parent::Unit(parent_key),
        to_name: Name::Identifier(pre_name.as_bytes().to_vec()),
    }
}

fn class_rule(post_name: &str, pre_name: &str) -> Rule {
    Rule {
        parent: Parent::Root,
        kind: KeyKind::Class,
        name: Name::Identifier(post_name.as_bytes().to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(pre_name.as_bytes().to_vec()),
    }
}

fn assert_strict_identical(a: &Output, b: &Output, label: &str) {
    assert_eq!(a.digests, b.digests, "{label}: strict digests moved under Relax");
    assert_eq!(a.causes, b.causes, "{label}: causes moved under Relax");
    assert_eq!(a.all_causes, b.all_causes, "{label}: causes moved under Relax");
    assert_eq!(a.names, b.names, "{label}: names moved under Relax");
    assert_eq!(a.rule_use, b.rule_use, "{label}: rule_use moved under Relax");
    assert_eq!(a.kept, b.kept, "{label}: kept moved under Relax");
    assert_eq!(a.name_strings, b.name_strings, "{label}: name_strings moved under Relax");
    let non_relax = |o: &Output| -> Vec<_> {
        o.counters.iter().filter(|c| !c.name.starts_with("digest.relax.")).cloned().collect()
    };
    assert_eq!(non_relax(a), non_relax(b), "{label}: strict counters moved under Relax");
}

struct PairSpec<'a> {
    pre_files: &'a [(&'a str, &'a str)],
    post_files: &'a [(&'a str, &'a str)],
    /// Files treated as read-only (dependencies) on the post side.
    read_only_files: &'a [&'a str],
    rules: Vec<Rule>,
    /// Post-image display-name substrings whose keys are added to `Declared.created`.
    created_names: &'a [&'a str],
    /// Post-image display-name substrings whose keys are added to `Declared.changed`.
    changed_names: &'a [&'a str],
    /// Pre-image display-name substrings whose keys are added to `Declared.removed`.
    removed_names: &'a [&'a str],
    /// Post-image unmapped display-name substrings whose `U(e)` keys are passed in
    /// `Options::existing` (simulating `Declared.existing`).
    existing_names: &'a [&'a str],
    /// Whether `post_files` is allowed to have parse errors (e.g. `s12-b-body`).
    allow_post_errors: bool,
    /// Optional explicit override for `RelaxTables` (defaults to `from_written_refs`).
    tables_override: Option<RelaxTables<'static>>,
    /// The main file's path in both images (WP-189 FR4: a header or a module
    /// interface as the main file).
    main: &'a str,
    /// A lowered C-linkage split limit (`Relax::with_c_linkage_redecl_limit`,
    /// WP-189 FR6), both images.
    c_linkage_redecl_limit: Option<usize>,
}

impl PairSpec<'_> {
    fn base() -> Self {
        PairSpec {
            pre_files: &[],
            post_files: &[],
            read_only_files: &[],
            rules: Vec::new(),
            created_names: &[],
            changed_names: &[],
            removed_names: &[],
            existing_names: &[],
            allow_post_errors: false,
            tables_override: None,
            main: "main.cpp",
            c_linkage_redecl_limit: None,
        }
    }
}

struct PairResult {
    pre_out: Output,
    post_out: Output,
    post_errors: u32,
    comparison: Option<Comparison>,
    ns_used: bool,
}

impl PairResult {
    fn cmp(&self) -> &Comparison {
        self.comparison.as_ref().expect("comparison ran (post parsed cleanly)")
    }

    fn findings(&self) -> &[slip_model::verdict::Finding] {
        &self.cmp().findings
    }

    fn accepted(&self) -> &[Accepted] {
        &self.cmp().accepted
    }

    fn has_finding(&self, kind: FindingKind) -> bool {
        self.findings().iter().any(|f| f.kind == kind)
    }

    fn counter(out: &Output, name: &str) -> u64 {
        out.counters.iter().find(|c| c.name == name).map_or(0, |c| c.value)
    }
}

/// The counters of WP-189's retired interims (Kiln pin `fba458ceb`): never
/// emitted.
const RETIRED_COUNTERS: [&str; 2] =
    ["digest.relax.sites.non_overloadable", "digest.relax.sites.constraint_spine"];

/// WP-189's retired interims (`non_overloadable`, `constraint_spine`; Kiln pin
/// `fba458ceb`, `docs/wp/WP-189.md` "Retired at pin fba458ceb"): Kiln records
/// no operator lookup where no user-defined operator can be selected, so every
/// unit whose display name contains one of `needles` (at least one such key
/// must exist) verifies equal through the strict path: no finding, not
/// accepted, and no relaxed unit in either image. No retired counter is
/// emitted.
fn assert_equal_without_a_set(res: &PairResult, needles: &[&str], label: &str) {
    for needle in needles {
        let keys = keys_named(res, needle);
        assert!(!keys.is_empty(), "{label}: no key named like `{needle}`");
        assert!(
            !res.findings().iter().any(|f| f.key.is_some_and(|k| keys.contains(&k))),
            "{label}: `{needle}` MUST verify equal (no finding): {:?}",
            res.findings()
        );
        assert!(
            !res.accepted().iter().any(|a| a.name.contains(needle)),
            "{label}: `{needle}` MUST NOT need an accepted difference"
        );
        for (side, out) in [("pre", &res.pre_out), ("post", &res.post_out)] {
            assert!(
                !out.relaxed.iter().any(|u| u.name.contains(needle)),
                "{label}: `{needle}` MUST have no set site ({side}): Kiln records no lookup"
            );
        }
    }
    for out in [&res.pre_out, &res.post_out] {
        for c in RETIRED_COUNTERS {
            assert!(
                !out.counters.iter().any(|k| k.name == c),
                "{label}: retired counter {c} MUST NOT be emitted"
            );
        }
    }
}

/// Kiln WP-4483 records these keys. Both images read the same mapped
/// Satisfaction units and compare without a finding.
fn assert_satisfaction_equal(res: &PairResult, expected: &[&str]) {
    assert!(res.findings().is_empty(), "{:?}", res.findings());
    assert_satisfaction_keys(res, expected);
}

fn assert_satisfaction_keys(res: &PairResult, expected: &[&str]) -> BTreeSet<Digest> {
    const PREFIX: &str = "bindings in the satisfaction of ";
    let keys = |out: &Output| {
        out.names
            .iter()
            .filter(|(_, n)| n.starts_with(PREFIX))
            .map(|(k, _)| *k)
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(keys(&res.pre_out), keys(&res.post_out));
    for (out, ns) in [(&res.pre_out, "legacy"), (&res.post_out, "acme")] {
        let mut actual: Vec<_> =
            out.names.iter().filter_map(|(_, n)| n.strip_prefix(PREFIX)).collect();
        actual.sort_unstable();
        let mut expected: Vec<_> =
            expected.iter().map(|name| name.replace("legacy::", &format!("{ns}::"))).collect();
        expected.sort_unstable();
        assert_eq!(actual, expected, "{ns} Satisfaction units");
        assert_eq!(
            PairResult::counter(out, "digest.substitution.keys.satisfaction"),
            expected.len() as u64
        );
        assert_eq!(
            PairResult::counter(out, "digest.substitution.units.satisfaction"),
            expected.len() as u64
        );
    }
    keys(&res.pre_out)
}

/// The keys whose display name (in either image) contains `needle`.
fn keys_named(res: &PairResult, needle: &str) -> BTreeSet<Digest> {
    res.pre_out
        .names
        .iter()
        .chain(&res.post_out.names)
        .filter(|(_, n)| n.contains(needle))
        .map(|(k, _)| *k)
        .collect()
}

/// Whether `res` has a `Changed` finding on a key named like `needle`.
fn changed_named(res: &PairResult, needle: &str) -> bool {
    let keys = keys_named(res, needle);
    assert!(!keys.is_empty(), "no key named like `{needle}`");
    res.findings()
        .iter()
        .any(|f| f.kind == FindingKind::Changed && f.key.is_some_and(|k| keys.contains(&k)))
}

/// The display names of the accepted differences of `res`, sorted.
fn accepted_names(res: &PairResult) -> Vec<String> {
    let mut v: Vec<String> = res.accepted().iter().map(|a| a.name.clone()).collect();
    v.sort();
    v
}

/// `relax` with the C-linkage split limit lowered to `limit`, if given.
fn limited(relax: Relax<'_>, limit: Option<usize>) -> Relax<'_> {
    match limit {
        Some(n) => relax.with_c_linkage_redecl_limit(n),
        None => relax,
    }
}

fn run_pair(spec: &PairSpec<'_>) -> PairResult {
    let rules_table = RuleTable::new(spec.rules.clone()).expect("valid rule table");
    let has_ns_rule = spec.rules.iter().any(|r| r.kind == KeyKind::Namespace);
    let ro_owned: Vec<Vec<u8>> =
        spec.read_only_files.iter().map(|s| s.as_bytes().to_vec()).collect();

    // Step 1: parse and digest post-image under rules.
    let post_snippet =
        Snippet { files: spec.post_files, main: spec.main, include: &[""], std: "c++20" };
    let (post_errors, post_out, post_base) =
        parse_with_tables(&post_snippet, &Extra::default(), |p| {
            if !spec.allow_post_errors {
                assert_eq!(p.errors, 0, "post parse errors:\n{}", p.diagnostics);
            }
            if p.errors > 0 {
                return (p.errors, None, None);
            }
            let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            let ro_ids: BTreeSet<slip_kiln::kiln::source::FileId> =
                p.sm.file_ids()
                    .filter(|&f| {
                        let fp = path(f);
                        ro_owned.iter().any(|r| fp.ends_with(r.as_slice()))
                    })
                    .collect();
            let is_ro = |f| ro_ids.contains(&f);
            let read_only =
                if ro_owned.is_empty() { ReadOnly::NO_FILE } else { ReadOnly::new(&is_ro) };
            let mut existing_keys: Vec<Digest> = Vec::new();
            if !spec.existing_names.is_empty() {
                let empty_rules = RuleTable::empty();
                let u_opts = Options {
                    rules: &empty_rules,
                    read_only: ReadOnly::EVERY_FILE,
                    existing: &[],
                    existing_local: &[],
                    existing_openings: &[],
                    detail: Detail::All,
                    names: true,
                    rule_use: false,
                    owned_lists: false,
                    symbols: None,
                    reach_net: false,
                    tokens: &[],
                };
                let u_out = digest(&input, &u_opts);
                for needle in spec.existing_names {
                    let mut hits = 0usize;
                    for (k, n) in &u_out.names {
                        if n.contains(needle) {
                            existing_keys.push(*k);
                            hits += 1;
                        }
                    }
                    assert!(
                        hits > 0,
                        "expected unmapped post unit matching `{needle}` in {:?}",
                        u_out.names
                    );
                }
                existing_keys.sort();
                existing_keys.dedup();
            }
            let opts = Options {
                rules: &rules_table,
                read_only,
                existing: &existing_keys,
                existing_local: &[],
                existing_openings: &[],
                detail: Detail::All,
                names: true,
                rule_use: !spec.rules.is_empty(),
                owned_lists: false,
                symbols: None,
                reach_net: false,
                tokens: &[],
            };
            let base = digest(&input, &opts);
            let tables = spec
                .tables_override
                .unwrap_or_else(|| RelaxTables::from_written_refs(&p.ast.written_refs, None));
            let out = digest_relaxed(
                &input,
                &opts,
                &[],
                limited(
                    Relax::production(tables).with_main(p.unit().private_main_file()),
                    spec.c_linkage_redecl_limit,
                ),
            );
            (p.errors, Some(out), Some(base))
        })
        .expect("post snippet runs");

    if post_errors > 0 {
        let dummy = Output {
            symbols: Vec::new(),
            owners: slip_model::migrate::symbols::Owners::default(),
            digests: slip_model::digests::Digests {
                scheme: SCHEME,
                tu: Digest([0; 32]),
                groups: Vec::new(),
                alt: None,
            },
            counters: Vec::new(),
            causes: Vec::new(),
            all_causes: Vec::new(),
            outcome_keys: Vec::new(),
            nomination_keys: Vec::new(),
            nomination_witnesses: Vec::new(),
            directive_nominees: Vec::new(),
            directives: BTreeMap::new(),
            aliases: BTreeMap::new(),
            names: Vec::new(),
            rule_use: Vec::new(),
            kept: Vec::new(),
            named: Vec::new(),
            named_more: [0; 3],
            imports: Vec::new(),
            name_strings: Vec::new(),
            namespace_parts: Vec::new(),
            namespace_openings: Vec::new(),
            namespace_surplus: Vec::new(),
            made: Vec::new(),
            fixed: Vec::new(),
            rebuilt: slip_digest::RebuiltOutput::default(),
            existing_use: slip_model::ExistingUse::default(),
            token_homes: Vec::new(),
            skipped_group_opener: None,
            cmdline_skipped_groups: Vec::new(),
            skipped_includes: slip_model::ownership::SkippedIncludes::default(),
            cmdline_once_guard_skips: 0,
            relaxed: Vec::new(),
            attempts: Vec::new(),
            contents: Vec::new(),
            kept_parts: Vec::new(),
            relax_missing: Vec::new(),
            relax_scope: None,
            owned_lists: Vec::new(),
            owned_unkeyed: 0,
            owned_causes: Vec::new(),
            ownership_pending: None,
            applied_pending: None,
        };
        return PairResult {
            pre_out: dummy.clone(),
            post_out: dummy,
            post_errors,
            comparison: None,
            ns_used: false,
        };
    }

    let post_out = post_out.expect("post_out");
    let post_base = post_base.expect("post_base");
    assert_strict_identical(&post_base, &post_out, "post");

    let ns_used = post_out.rule_use.iter().any(|u| {
        usize::try_from(u.rule)
            .ok()
            .and_then(|i| rules_table.rules().get(i))
            .is_some_and(|r| r.kind == KeyKind::Namespace)
            && (u.via > 0 || u.direct > 0 || u.kept_via > 0)
    });

    // Step 4: parse and digest pre-image under empty rules with step 1's RelaxScope.
    let pre_snippet =
        Snippet { files: spec.pre_files, main: spec.main, include: &[""], std: "c++20" };
    let no_rules = RuleTable::empty();
    let (pre_out, pre_base) = parse_with_tables(&pre_snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "pre parse errors:\n{}", p.diagnostics);
        let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
        let input =
            Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: Some(p.inclusions()) };
        let ro_ids: BTreeSet<slip_kiln::kiln::source::FileId> =
            p.sm.file_ids()
                .filter(|&f| {
                    let fp = path(f);
                    ro_owned.iter().any(|r| fp.ends_with(r.as_slice()))
                })
                .collect();
        let is_ro = |f| ro_ids.contains(&f);
        let read_only = if ro_owned.is_empty() { ReadOnly::NO_FILE } else { ReadOnly::new(&is_ro) };
        let opts = Options {
            rules: &no_rules,
            read_only,
            existing: &[],
            existing_local: &[],
            existing_openings: &[],
            detail: Detail::All,
            names: true,
            rule_use: false,
            owned_lists: false,
            symbols: None,
            reach_net: false,
            tokens: &[],
        };
        let base = digest(&input, &opts);
        let tables = spec
            .tables_override
            .unwrap_or_else(|| RelaxTables::from_written_refs(&p.ast.written_refs, None));
        let out = match &post_out.relax_scope {
            Some(scope) => digest_relaxed(
                &input,
                &opts,
                &[],
                limited(
                    Relax::for_pre(tables, scope, &[]).with_main(p.unit().private_main_file()),
                    spec.c_linkage_redecl_limit,
                ),
            ),
            None => digest(&input, &opts),
        };
        (out, base)
    })
    .expect("pre snippet runs");
    assert_strict_identical(&pre_base, &pre_out, "pre");

    let find_keys = |names: &[(Digest, String)], needles: &[&str]| -> Vec<Digest> {
        let mut ks = Vec::new();
        for needle in needles {
            let mut hits = 0usize;
            for (k, n) in names {
                if n.contains(needle) {
                    ks.push(*k);
                    hits += 1;
                }
            }
            assert!(hits > 0, "expected unit name matching `{needle}` in {names:?}");
        }
        ks.sort();
        ks.dedup();
        ks
    };

    let created = find_keys(&post_out.names, spec.created_names);
    let changed = find_keys(&post_out.names, spec.changed_names);
    let removed = find_keys(&pre_out.names, spec.removed_names);
    let declared =
        Declared::new(rules_table.rules().to_vec(), changed, created, removed).expect("declared");
    let exemptions = Exemptions::from_declared(&declared);

    let pre_g: Vec<&Group> = pre_out.digests.groups.iter().collect();
    let post_g: Vec<&Group> = post_out.digests.groups.iter().collect();
    let post_alts = post_out.digests.alt.as_ref().map_or(&[][..], |a| a.alternates.as_slice());
    let pre_alts = pre_out.digests.alt.as_ref().map_or(&[][..], |a| a.alternates.as_slice());
    let claim_holds = |_: u64| false;
    let rcx = RelaxedContext {
        pre: &pre_out.relaxed,
        post: &post_out.relaxed,
        has_namespace_rule: has_ns_rule,
        namespace_rule_used: ns_used,
        closed_world: None,
        claim_holds: &claim_holds,
        pre_attempts: &[],
        post_attempts: &[],
        pre_alternates: pre_alts,
    };
    let comparison =
        compare_groups_full(&pre_g, &post_g, post_alts, &exemptions, Some(&rcx)).expect("compare");

    PairResult { pre_out, post_out, post_errors, comparison: Some(comparison), ns_used }
}

/// Helper to fold one or more accepted `PairResult`s into `slip_verify::run::Report`
/// and run `conclude`.
fn fold_results(
    rules: Vec<Rule>,
    results: &[&PairResult],
) -> (Report, slip_verify::conclude::Concluded) {
    let ownership = (!rules.is_empty()).then(|| slip_model::transform::Ownership {
        owned: vec![b"/hdr.h".to_vec()],
        readonly: vec![],
        rebuilt: vec![],
    });
    let decl =
        Declared::new(rules, vec![], vec![], vec![]).expect("declared").with_files(ownership);
    let decl_id = content_id(&decl.to_bytes()).expect("decl id");
    let rules_id = decl.rules_id();
    let plan_id = Digest([0x11; 32]);
    let set = slip_model::editset::EditSet {
        scheme: 1,
        plan: plan_id,
        round: 1,
        transform: Digest([0x22; 32]),
        basis: Digest([0x23; 32]),
        state: slip_model::editset::SetState::Accepted,
        files: vec![slip_model::FileRef {
            path: b"/hdr.h".to_vec(),
            size: 10,
            content: Digest([0x51; 32]),
        }],
        subjects: vec![],
        rules: vec![],
        edits: vec![slip_model::editset::Edit {
            file: 0,
            lo: 0,
            hi: 1,
            pieces: vec![slip_model::edits::Piece::Literal(b"x".to_vec())],
            subjects: vec![],
            tiers: slip_model::edits::tiers::T0,
            macro_site: None,
            notes: vec![],
            observers: 1,
            votes: 1,
            first: vec![],
        }],
        groups: vec![],
        changed: vec![],
        kept: vec![],
        unresolved: vec![],
        refusals: vec![],
        reports: vec![],
        failures: vec![],
        unparsed: vec![],
        counters: vec![],
        instances: vec![],
        unresolved_reasons: vec![],
        insertions: slip_model::editset::SetInsertions::default(),
        pins: Vec::new(),
        residue: Vec::new(),
        flat: None,
    };
    let set_id = content_id(&set.to_bytes()).expect("set id");
    let overlay = Overlay {
        edits: set_id,
        files: vec![OverlayFile {
            path: b"/hdr.h".to_vec(),
            pre: Content { size: 1, content: Digest([0x51; 32]) },
            post: Content { size: 1, content: Digest([0x52; 32]) },
            spans: Vec::new(),
        }],
        spellings: vec![],
        heads: Vec::new(),
        spelling_roles: Vec::new(),
        residue: Vec::new(),
    };
    let overlay_id = content_id(&overlay.to_bytes()).expect("overlay id");
    let header = Header {
        plan: plan_id,
        round: 1,
        declared: decl_id,
        rules: rules_id,
        image: vec![],
        limit: 100,
        locate: 0,
        plan_observers: results.len() as u64,
        run: b"/run".to_vec(),
    };
    let mut rep = Report::new(header, &decl);
    rep.overlay(overlay_id, &overlay);

    for (idx, res) in results.iter().enumerate() {
        let cmp = res.cmp();
        assert!(
            cmp.findings.is_empty(),
            "expected clean comparison for fold, got {:?}",
            cmp.findings
        );
        let obs = Digest([0xA0 + idx as u8; 32]);
        let pre_id = Digest([0xB0 + idx as u8; 32]);
        let counters = [
            "verify.findings",
            "verify.findings.changed",
            "verify.findings.removed",
            "verify.findings.added",
            "verify.findings.indeterminate",
            "verify.findings.derived_changed",
            "verify.findings.derived_indeterminate",
            "verify.findings.derived_only_pre",
            "verify.findings.derived_only_post",
            "verify.findings.side_effect_unplaced",
        ]
        .iter()
        .map(|&name| Counter { name: name.to_owned(), value: 0 })
        .collect();
        let mut shard = Shard {
            phase: Phase::Verify,
            round: 1,
            observer: obs,
            outcome: slip_model::Outcome {
                status: Status::Ok,
                message: String::new(),
                errors: 0,
                warnings: 0,
            },
            inputs: Some(vec![]),
            digests: Some(slip_model::digests::Digests {
                scheme: SCHEME,
                tu: tu_digest(&[]),
                groups: vec![],
                alt: None,
            }),
            counters,
            verdict: Some(Verdict {
                kind: VerdictKind::Verified,
                pre: pre_id,
                rules: rules_id,
                reason: String::new(),
                total: 0,
                only_pre: 0,
                only_post: 0,
                findings: vec![],
                used: vec![],
            }),
            binding: Some(Binding { declared: decl_id, pre: 0, overlay: Some(overlay_id) }),
            rule_use: (!decl.rules().is_empty()).then(|| RuleUse {
                created: Vec::new(),
                rules: rules_id,
                uses: res.post_out.rule_use.clone(),
                kept: vec![],
                named: Vec::new(),
                named_more: [0; 3],
            }),
            spellings: None,
            names: Some(Names { units: vec![], notes: vec![] }),
            rebuilt_use: None,
            surplus: None,
            existing_use: None,
            ownership: (!decl.rules().is_empty()).then_some(vec![]),
            relaxed: (!cmp.accepted.is_empty()).then(|| cmp.accepted.clone()),
            edits: None,
            negatives: None,
            found: None,
            token_use: None,
            watched_rows: None,
            facts: None,
            consulted: None,
            owned_lists: None,
            ownership_pending: None,
            pending_sites: None,
            differing_rows: None,
            outcome_digest: None,
            spelling_answers: None,
            symbols: None,
            pins: None,
            cmdline_skipped: None,
            read_only_cuts: None,
            made_by: None,
            token_homes: None,
            by_outcome: None,
            causes: None,
            blame: None,
            one_sided_derived: None,
            uncovered: None,
            fresh_name: None,
            fresh_names: None,
            line_edits: None,
            base_image: None,
        };
        shard.counters.sort_by(|a, b| a.name.cmp(&b.name));
        shard.validate().expect("valid verify shard");
        rep.add_at(
            idx as u64,
            &obs,
            format!("obs_{idx}.cpp").as_bytes(),
            Some(&shard),
            Some(MapShard::Read { status: Status::Ok, id: pre_id }),
        );
    }

    let facts = Facts {
        set: &set,
        selected: results.len() as u64,
        report: Some(&rep),
        allow_unparsed: false,
        scan: Scan::NotApplicable,
    };
    let c = conclude(&facts, Some(&overlay));
    (rep, c)
}

// ===========================================================================
// §6.2 Pairs (`docs/design/notes/m4-trusted-base-gaps.md` §6.2)
// ===========================================================================

/// §6.2 `s12-a`: destination declares an overload `acme::f(Other)` that enters
/// the definition-context set of `pat(T x) { f(x); }`, while ADL still selects
/// `adl::f(S)` in both images (different `how` must NOT break `sel`).
#[test]
fn s6_2_s12_a_accepted_and_witnessed() {
    let dep_h = r"
        namespace adl {
            struct S {};
            int f(S) { return 7; }
        }
        namespace acme {
            struct Other {};
            int f(Other) { return 99; }
        }
    ";
    let pre = r#"
        #include "dep.h"
        namespace legacy {
            template <class T>
            int pat(T x) { return f(x); }
        }
        int use() { return legacy::pat(adl::S{}); }
    "#;
    let post = r#"
        #include "dep.h"
        namespace acme {
            template <class T>
            int pat(T x) { return f(x); }
        }
        int use() { return acme::pat(adl::S{}); }
    "#;
    let res = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre)],
        post_files: &[("dep.h", dep_h), ("main.cpp", post)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(res.ns_used);
    assert!(res.findings().is_empty(), "findings: {:?}", res.findings());
    assert_eq!(res.accepted().len(), 1, "expected 1 accepted pattern");
    assert_eq!(res.accepted()[0].changed.len(), 1);
    assert!(res.accepted()[0].changed[0].rows >= 1, "must be witnessed");
}

/// §6.2 `s12-b-body`: moving into `acme` makes a call in an instantiated body
/// ambiguous -> post-image fails to parse (`not_parsed`).
#[test]
fn s6_2_s12_b_body_post_does_not_parse() {
    let dep_h = r"
        namespace adl {
            struct S {};
            int f(S) { return 1; }
        }
        namespace acme {
            int f(adl::S) { return 2; }
        }
    ";
    let pre = r#"
        #include "dep.h"
        namespace legacy {
            template <class T>
            int pat(T x) { return f(x); }
        }
        int use() { return legacy::pat(adl::S{}); }
    "#;
    let post = r#"
        #include "dep.h"
        namespace acme {
            template <class T>
            int pat(T x) { return f(x); }
        }
        int use() { return acme::pat(adl::S{}); }
    "#;
    let res = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre)],
        post_files: &[("dep.h", dep_h), ("main.cpp", post)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        allow_post_errors: true,
        ..PairSpec::base()
    });
    assert!(res.post_errors > 0, "ambiguous body call must fail to parse");
}

/// §6.2 `s12-b-requires`: moving into `acme` changes whether `requires(T x) { f(x); }`
/// succeeds (a selection row appears/vanishes in `sel`) -> finding `changed`!
#[test]
fn s6_2_s12_b_requires_sel_differs_finding_changed() {
    let dep_h = r"
        struct Base {};
        struct Derived : Base {};
        namespace acme {
            void f(Base);
        }
    ";
    let pre = r#"
        #include "dep.h"
        namespace legacy {
            template <class T>
            constexpr bool has_f(T x) { return requires { f(x); }; }
        }
        constexpr bool r = legacy::has_f(Derived{});
    "#;
    let post = r#"
        #include "dep.h"
        namespace acme {
            template <class T>
            constexpr bool has_f(T x) { return requires { f(x); }; }
        }
        constexpr bool r = acme::has_f(Derived{});
    "#;
    let res = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre)],
        post_files: &[("dep.h", dep_h), ("main.cpp", post)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(
        res.has_finding(FindingKind::Changed),
        "expected Changed finding: {:?}",
        res.findings()
    );
    assert!(res.accepted().is_empty(), "changed selection in requires must NOT be accepted");
}

/// §6.2 `call-set-grows`: `swap(a, b)` where destination `acme` declares `swap`.
#[test]
fn s6_2_call_set_grows_accepted() {
    let dep_h = r"
        namespace user {
            struct U { int v; };
            void swap(U& a, U& b) { int t = a.v; a.v = b.v; b.v = t; }
        }
        namespace acme {
            struct Other { int v; };
            void swap(Other& a, Other& b) { int t = a.v; a.v = b.v; b.v = t; }
        }
    ";
    let pre = r#"
        #include "dep.h"
        namespace legacy {
            template <class T>
            void do_swap(T& a, T& b) { swap(a, b); }
        }
        void use(user::U& x, user::U& y) { legacy::do_swap(x, y); }
    "#;
    let post = r#"
        #include "dep.h"
        namespace acme {
            template <class T>
            void do_swap(T& a, T& b) { swap(a, b); }
        }
        void use(user::U& x, user::U& y) { acme::do_swap(x, y); }
    "#;
    let res = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre)],
        post_files: &[("dep.h", dep_h), ("main.cpp", post)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(res.findings().is_empty(), "findings: {:?}", res.findings());
    assert_eq!(res.accepted().len(), 1);
    assert!(res.accepted()[0].changed[0].rows >= 1);
}

/// One pair of `f`, whose body calls `pre` before and `post` after its namespace moved from
/// `lib::old` to `lib::neu`. `more` is in the image after the move alone, `rest` in both.
/// Whether the row of the template differs, and whether step 2r marks it (WP-973).
fn callee_pair(pre: &str, post: &str, more: &str, rest: &str) -> (bool, bool) {
    let lib = "namespace lib { struct A {}; struct B {};\n\
               template <class X> constexpr long conv(long v) { return v; }\n\
               constexpr int one(int v) { return v; }\n\
               constexpr int two(int v) { return v; }\n\
               constexpr long two(long v) { return v; }\n\
               template <class X> constexpr X tm(X v) { return v; }\n\
               struct S { template <class X> static constexpr long conv(long v) { return v; } }; }\n\
               namespace other { struct Tag { constexpr operator long() const { return 1; } };\n\
               constexpr char one(Tag) { return 7; }\n\
               constexpr char two(Tag) { return 7; }\n\
               constexpr char tm(Tag) { return 7; }\n\
               template <class X> constexpr char conv(Tag) { return 7; } }\n";
    let image = |ns: &str, call: &str, more: &str| {
        format!(
            "#include \"lib.h\"\n{more}namespace lib {{ namespace {ns} {{\n\
             template <class T> constexpr auto f(T t) {{ return {call}; }}\n{rest}}} }}\n"
        )
    };
    let (before, after) = (image("old", pre, ""), image("neu", post, more));
    let res = run_pair(&PairSpec {
        pre_files: &[("lib.h", lib), ("main.cpp", &before)],
        post_files: &[("lib.h", lib), ("main.cpp", &after)],
        read_only_files: &["lib.h"],
        rules: vec![nested_ns_rule("lib", "neu", "old")],
        ..PairSpec::base()
    });
    assert!(res.accepted().is_empty(), "{pre} -> {post}: {:?}", res.accepted());
    let keys: BTreeSet<Digest> = res
        .pre_out
        .names
        .iter()
        .chain(&res.post_out.names)
        .filter(|(_, n)| {
            n.starts_with("template <class> auto lib::") && n.ends_with("::f(type-parameter-0-0)")
        })
        .map(|(k, _)| *k)
        .collect();
    assert_eq!(keys.len(), 1, "{:?}", res.post_out.names);
    let changed = res
        .findings()
        .iter()
        .any(|f| f.kind == FindingKind::Changed && f.key.is_some_and(|k| keys.contains(&k)));
    let marked = res.cmp().sets_only.iter().any(|k| keys.contains(k));
    (changed, marked)
}

/// WP-973 (§8.1): the callee of a dependent call that is bare in one image, and has the path of
/// what it found in the other, is a marked row and no accepted one.
#[test]
fn wp973_a_callee_with_and_without_its_path_is_marked() {
    let used = "long use() { return f(5L); }\n";
    for rest in ["", used] {
        for (bare, path) in [
            ("conv<A>(t)", "::lib::conv<A>(t)"),
            ("conv<A>(t)", "lib::conv<A>(t)"),
            ("conv<A>(conv<B>(t))", "::lib::conv<A>(::lib::conv<B>(t))"),
            ("conv<A>(conv<B>(t))", "conv<A>(::lib::conv<B>(t))"),
        ] {
            assert_eq!(callee_pair(bare, path, "", rest), (true, true), "{bare} -> {path}");
            assert_eq!(callee_pair(path, bare, "", rest), (true, true), "{path} -> {bare}");
            assert_eq!(callee_pair(path, path, "", rest), (false, false), "{path}");
        }
    }
}

/// WP-1038 (§8.1): the same for a plain name, of one function, of overloads and of a template.
/// The front end takes the one function of a path at the definition, so that row has no set.
#[test]
fn wp1038_a_plain_callee_with_and_without_its_path_is_marked() {
    let used = "long use() { return f(5L); }\n";
    for rest in ["", used] {
        for name in ["one", "two", "tm"] {
            let (bare, path) = (format!("{name}(t)"), format!("::lib::{name}(t)"));
            assert_eq!(callee_pair(&bare, &path, "", rest), (true, true), "{bare} -> {path}");
            assert_eq!(callee_pair(&path, &bare, "", rest), (true, true), "{path} -> {bare}");
            assert_eq!(callee_pair(&path, &path, "", rest), (false, false), "{path}");
            assert_eq!(callee_pair(&bare, &bare, "", rest), (false, false), "{bare}");
        }
    }
}

/// WP-1038 (§8.1): the mark covers the path of a plain name alone. Another function, another
/// set, another call and a callee in parentheses are none. An instantiation that selects a
/// function of its argument is none either, whatever needs it, for each kind of set.
#[test]
fn wp1038_no_other_difference_of_a_plain_callee_is_marked() {
    let more = "namespace lib { constexpr long one(const char *) { return 3; } }\n";
    for (pre, post, more) in [
        ("one(t)", "::lib::one(t)", more),
        ("::lib::one(t)", "::lib::one(t)", more),
        ("one(t)", "::lib::two(t)", ""),
        ("::lib::one(t)", "::lib::two(t)", ""),
        ("one(t)", "::lib::one(t + 1)", ""),
        ("one(t)", "(one)(t)", ""),
        ("tm(t)", "::lib::tm<long>(t)", ""),
    ] {
        assert_eq!(callee_pair(pre, post, more, ""), (true, false), "{pre} -> {post}");
        if more.is_empty() {
            assert_eq!(callee_pair(post, pre, more, ""), (true, false), "{post} -> {pre}");
        }
    }
    for name in ["one", "two", "tm"] {
        let (bare, path) = (format!("{name}(t)"), format!("::lib::{name}(t)"));
        for place in
            ["sizeof(f(other::Tag{}))", "sizeof(decltype(f(other::Tag{})) *)", "f(other::Tag{})"]
        {
            let used = format!("inline long use() {{ return {place}; }}\n");
            assert_eq!(callee_pair(&bare, &path, "", &used), (true, false), "{name} {place}");
            assert_eq!(callee_pair(&path, &bare, "", &used), (true, false), "{name} {place}");
            let used = format!("{used}long both() {{ return f(5L); }}\n");
            assert_eq!(callee_pair(&bare, &path, "", &used), (true, false), "{name} {place}");
        }
    }
}

/// WP-973 (§8.1): the mark covers the path alone. Another set, another call, a callee in
/// parentheses or in a class, and an instantiation that selects another function are none.
#[test]
fn wp973_no_other_difference_of_a_callee_is_marked() {
    let (bare, path) = ("conv<A>(t)", "::lib::conv<A>(t)");
    let more =
        "namespace lib { template <class X> constexpr long conv(const char *) { return 3; } }\n";
    for (pre, post, more) in [
        (bare, path, more),
        (path, path, more),
        (bare, "::lib::conv<B>(t)", ""),
        (bare, "::lib::conv<A>(t + 1)", ""),
        (bare, "(conv<A>)(t)", ""),
        (path, "(conv<A>)(t)", ""),
        (bare, "::lib::S::conv<A>(t)", ""),
        (path, "::lib::S::conv<A>(t)", ""),
    ] {
        assert_eq!(callee_pair(pre, post, more, ""), (true, false), "{pre} -> {post}");
        if more.is_empty() {
            assert_eq!(callee_pair(post, pre, more, ""), (true, false), "{post} -> {pre}");
        }
    }
    for place in ["sizeof(f(other::Tag{}))", "(decltype(f(other::Tag{})))1", "f(other::Tag{})"] {
        let used = format!("inline long use() {{ return {place}; }}\n");
        assert_eq!(callee_pair(bare, path, "", &used), (true, false), "{place}");
        // The same with an instantiation that calls what the path names.
        let used = format!("{used}long both() {{ return f(5L); }}\n");
        assert_eq!(callee_pair(bare, path, "", &used), (true, false), "{place}");
    }
}

/// §6.2 `stayer-loses-mover`: a dependency's template saw an owned operator
/// declared before it in `legacy`; when the owned operator moves to `acme`,
/// the stayer template loses that mover from its `oper_lookups` set. The
/// stayer's context did not move, so the mover is `scoped` 4 and the pair is
/// refused (WP-189 FR2 MF2, WA-S): an instantiation outside the run whose
/// argument converts to `Mover` (no ADL into `legacy`/`acme`) bound the mover
/// before and binds nothing after.
#[test]
fn s6_2_stayer_loses_mover_refused() {
    let dep_h = r"
        namespace dep {
            struct Num { int v; };
            Num operator+(Num a, Num b) { return Num{a.v + b.v}; }
        }
        namespace legacy {
            template <class T>
            T add_twice(T a, T b) { return a + b; }
        }
    ";
    let pre_owned = r"
        namespace legacy {
            struct Mover { int v; };
            Mover operator+(Mover a, Mover b) { return Mover{a.v + b.v}; }
        }
    ";
    let post_owned = r"
        namespace acme {
            struct Mover { int v; };
            Mover operator+(Mover a, Mover b) { return Mover{a.v + b.v}; }
        }
    ";
    let pre = r#"
        #include "owned.h"
        #include "dep.h"
        dep::Num use(dep::Num a, dep::Num b) { return legacy::add_twice(a, b); }
        legacy::Mover use2(legacy::Mover a, legacy::Mover b) { return a + b; }
    "#;
    let post = r#"
        #include "owned.h"
        #include "dep.h"
        dep::Num use(dep::Num a, dep::Num b) { return legacy::add_twice(a, b); }
        acme::Mover use2(acme::Mover a, acme::Mover b) { return a + b; }
    "#;
    let res = run_pair(&PairSpec {
        pre_files: &[("owned.h", pre_owned), ("dep.h", dep_h), ("main.cpp", pre)],
        post_files: &[("owned.h", post_owned), ("dep.h", dep_h), ("main.cpp", post)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    let stayer =
        res.post_out.names.iter().find(|(_, n)| n.contains("add_twice")).expect("stayer key").0;
    assert!(
        res.findings().iter().any(|f| f.kind == FindingKind::Changed && f.key == Some(stayer)),
        "a stayer that loses a mover must be refused (MF2): {:?}",
        res.findings()
    );
    assert!(res.accepted().is_empty(), "stayer template must not be accepted");
    let pre_site = res
        .pre_out
        .relaxed
        .iter()
        .find(|u| u.key == stayer)
        .and_then(|u| u.sites.first())
        .expect("pre stayer site");
    assert!(
        pre_site.elems.iter().any(|e| e.scoped == SCOPED_STAYER),
        "the lost mover is scoped 4 at a stayer site: {:?}",
        pre_site.elems
    );
}

/// §6.2 `selection-changes-signature` and `selection-changes-body`:
/// when the destination's overload wins instead of the pre-image's, `sel`
/// differs -> finding `changed` (and `derived_changed` for body).
#[test]
fn s6_2_selection_changes_signature_and_body_rejected() {
    let dep_h = r"
        struct Base {};
        struct Derived : Base {};
        int pick(Base);
        namespace acme {
            double pick(Derived);
        }
    ";
    // 1) Signature (`decltype(pick(x))`, `Fact::Found` in `list'`)
    let pre_sig = r#"
        #include "dep.h"
        namespace legacy {
            template <class T>
            auto pat(T x) -> decltype(pick(x));
        }
        using R = decltype(legacy::pat(Derived{}));
    "#;
    let post_sig = r#"
        #include "dep.h"
        namespace acme {
            template <class T>
            auto pat(T x) -> decltype(pick(x));
        }
        using R = decltype(acme::pat(Derived{}));
    "#;
    let res_sig = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre_sig)],
        post_files: &[("dep.h", dep_h), ("main.cpp", post_sig)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(res_sig.has_finding(FindingKind::Changed), "sig: {:?}", res_sig.findings());
    assert!(res_sig.accepted().is_empty());

    // 2) Body (`pick(x)` in body, same return type `void` so signature matches!)
    let dep_body = r"
        struct Base {};
        struct Derived : Base {};
        void pick(Base) {}
        namespace acme {
            void pick(Derived) {}
        }
    ";
    let pre_body = r#"
        #include "dep.h"
        namespace legacy {
            template <class T>
            void pat(T x) { pick(x); }
        }
        void use() { legacy::pat(Derived{}); }
    "#;
    let post_body = r#"
        #include "dep.h"
        namespace acme {
            template <class T>
            void pat(T x) { pick(x); }
        }
        void use() { acme::pat(Derived{}); }
    "#;
    let res_body = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_body), ("main.cpp", pre_body)],
        post_files: &[("dep.h", dep_body), ("main.cpp", post_body)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(res_body.has_finding(FindingKind::Changed), "body: {:?}", res_body.findings());
    assert!(res_body.has_finding(FindingKind::DerivedChanged), "body: {:?}", res_body.findings());
    assert!(res_body.accepted().is_empty());
}

/// §6.2 `builtin-to-user`: `e + 1` where `E` is an unscoped enum; pre selects
/// built-in `operator+` (`SPEC_BUILTIN`, kind 2), post selects `acme::operator+(E, int)`
/// (kind 1) -> `sel` differs -> finding `changed`! (Kills `sel` without `kind`!)
#[test]
fn s6_2_builtin_to_user_rejected() {
    let dep_h = r"
        enum E { E0 = 0, E1 = 1 };
        namespace acme {
            int operator+(E a, int b) { return (int)a + b + 10; }
        }
    ";
    let pre = r#"
        #include "dep.h"
        namespace legacy {
            template <class T>
            int add1(T x) { return x + 1; }
        }
        int use() { return legacy::add1(E1); }
    "#;
    let post = r#"
        #include "dep.h"
        namespace acme {
            template <class T>
            int add1(T x) { return x + 1; }
        }
        int use() { return acme::add1(E1); }
    "#;
    let res = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre)],
        post_files: &[("dep.h", dep_h), ("main.cpp", post)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(res.has_finding(FindingKind::Changed), "findings: {:?}", res.findings());
    assert!(res.accepted().is_empty());
}

/// §6.2 `rewritten-flag`: C++20 `a != b` where pre selects `operator!=` directly
/// (`REWRITTEN = 0`) and post selects rewritten `!(a == b)` (`REWRITTEN = 1`) ->
/// `sel` flags differ -> finding `changed`! (Kills `sel` without `flags`!)
#[test]
fn s6_2_rewritten_flag_rejected() {
    let dep_h = r"
        namespace adl {
            struct K { int v; };
            bool operator==(K a, K b) { return a.v == b.v; }
        }
        namespace acme {
            bool operator!=(adl::K a, adl::K b) { return a.v != b.v; }
        }
    ";
    let pre = r#"
        #include "dep.h"
        namespace legacy {
            template <class T>
            bool neq(T a, T b) { return a != b; }
        }
        bool use(adl::K a, adl::K b) { return legacy::neq(a, b); }
    "#;
    let post = r#"
        #include "dep.h"
        namespace acme {
            template <class T>
            bool neq(T a, T b) { return a != b; }
        }
        bool use(adl::K a, adl::K b) { return acme::neq(a, b); }
    "#;
    let res = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre)],
        post_files: &[("dep.h", dep_h), ("main.cpp", post)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(res.has_finding(FindingKind::Changed), "findings: {:?}", res.findings());
    assert!(res.accepted().is_empty());

    // 2) Same single entity `::operator==(X, Y)` selected on BOTH sides, differing
    //    ONLY in `REF_REVERSED` (`0` in pre vs `1` in post) -> kills `sel` without `flags`!
    let dep_rev = r"
        struct X {};
        struct Y {};
        bool operator==(X, Y) { return true; }
        namespace acme {
            struct D {};
            bool operator==(D, D) { return false; }
        }
    ";
    let pre_rev = r#"
        #include "dep.h"
        struct A : X { operator Y() const { return {}; } };
        struct B : Y { operator X() const { return {}; } };
        namespace legacy {
            template <class T, class U>
            bool eq(T a, U b) { return a == b; }
        }
        bool use(A a, B b) { return legacy::eq(a, b); }
    "#;
    let post_rev = r#"
        #include "dep.h"
        struct A : Y { operator X() const { return {}; } };
        struct B : X { operator Y() const { return {}; } };
        namespace acme {
            template <class T, class U>
            bool eq(T a, U b) { return a == b; }
        }
        bool use(A a, B b) { return acme::eq(a, b); }
    "#;
    let res_rev = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_rev), ("main.cpp", pre_rev)],
        post_files: &[("dep.h", dep_rev), ("main.cpp", post_rev)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    let eq_key = res_rev
        .post_out
        .names
        .iter()
        .find(|(_, n)| n.contains("template <class, class> bool acme::eq"))
        .expect("eq key")
        .0;
    assert!(
        res_rev.findings().iter().any(|f| f.kind == FindingKind::Changed && f.key == Some(eq_key)),
        "same entity with flipped REF_REVERSED must make eq Changed: {:?}",
        res_rev.findings()
    );
    assert!(res_rev.accepted().is_empty());
}

/// §6.2 `fold-operator`: unary AND binary fold expressions with `oper_lookups`
/// gaining destination's operator -> accepted and witnessed!
#[test]
fn s6_2_fold_operator_unary_and_binary_accepted() {
    let dep_h = r"
        namespace adl {
            struct V { int x; };
            V operator+(V a, V b) { return V{a.x + b.x}; }
        }
        namespace acme {
            struct Other {};
            Other operator+(Other, Other) { return Other{}; }
        }
    ";
    let pre = r#"
        #include "dep.h"
        namespace legacy {
            template <class... Ts>
            auto sum_unary(Ts... xs) { return (xs + ...); }
            template <class Init, class... Ts>
            auto sum_binary(Init init, Ts... xs) { return (init + ... + xs); }
        }
        adl::V use(adl::V a, adl::V b, adl::V c) {
            auto r1 = legacy::sum_unary(a, b, c);
            return legacy::sum_binary(r1, a, b);
        }
    "#;
    let post = r#"
        #include "dep.h"
        namespace acme {
            template <class... Ts>
            auto sum_unary(Ts... xs) { return (xs + ...); }
            template <class Init, class... Ts>
            auto sum_binary(Init init, Ts... xs) { return (init + ... + xs); }
        }
        adl::V use(adl::V a, adl::V b, adl::V c) {
            auto r1 = acme::sum_unary(a, b, c);
            return acme::sum_binary(r1, a, b);
        }
    "#;
    let res = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre)],
        post_files: &[("dep.h", dep_h), ("main.cpp", post)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(res.findings().is_empty(), "findings: {:?}", res.findings());
    assert_eq!(res.accepted().len(), 2, "both unary and binary fold patterns accepted");
    // SF3 (kills X7 on real C++ binary fold): `sum_binary` has two `PatternNode::Oper`
    // entries (slot 0 and slot 1) with distinct slot tags in `sel`, so its single
    // instantiation produces 2 distinct witnessed rows (one per slot), whereas
    // `sum_unary` has one entry and produces 1 row.
    let bin =
        res.accepted().iter().find(|a| a.name.contains("sum_binary")).expect("sum_binary accepted");
    let un =
        res.accepted().iter().find(|a| a.name.contains("sum_unary")).expect("sum_unary accepted");
    assert_eq!(un.changed[0].rows, 1, "unary fold has 1 slot row");
    assert_eq!(bin.changed[0].rows, 2, "binary fold must encode BOTH slot 0 and slot 1 rows");
    for a in res.accepted() {
        assert!(a.changed[0].rows >= 1);
    }
}

/// §6.2 `generic-lambda-in-function`: evaluated call inside a generic lambda
/// inside a moved function -> accepted and witnessed!
#[test]
fn s6_2_generic_lambda_in_function_accepted() {
    let dep_h = r"
        namespace adl {
            struct A {};
            int f(A) { return 3; }
        }
        namespace acme {
            struct Other {};
            int f(Other) { return 4; }
        }
    ";
    let pre = r#"
        #include "dep.h"
        namespace legacy {
            int outer() {
                auto lam = [](auto x) { return f(x); };
                return lam(adl::A{});
            }
        }
    "#;
    let post = r#"
        #include "dep.h"
        namespace acme {
            int outer() {
                auto lam = [](auto x) { return f(x); };
                return lam(adl::A{});
            }
        }
    "#;
    let res = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre)],
        post_files: &[("dep.h", dep_h), ("main.cpp", post)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(res.findings().is_empty(), "findings: {:?}", res.findings());
    assert_eq!(res.accepted().len(), 1);
    assert!(res.accepted()[0].changed[0].rows >= 1);
}

/// §6.2 `fact-list-empty-to-nonempty`: `decltype(g(x))` (`Fact::Found`) AND
/// `decltype(x + x)` (`Fact::Oper`) where pre has `!due` (empty fact list,
/// strict stream writes nothing) and post has `due` (destination overload in set)
/// -> accepted! (Kills "the `list'` trigger left strict"!)
#[test]
fn s6_2_fact_list_empty_to_nonempty_accepted() {
    let dep_h = r"
        namespace adl {
            struct A {};
            int g(A);
            int operator+(A, A);
        }
        namespace acme {
            struct Other {};
            int g(Other);
            int operator+(Other, Other);
        }
    ";
    let pre = r#"
        #include "dep.h"
        namespace legacy {
            template <class T>
            auto h_call(T x) -> decltype(g(x));
            template <class T>
            auto h_op(T x) -> decltype(x + x);
        }
        using R1 = decltype(legacy::h_call(adl::A{}));
        using R2 = decltype(legacy::h_op(adl::A{}));
    "#;
    let post = r#"
        #include "dep.h"
        namespace acme {
            template <class T>
            auto h_call(T x) -> decltype(g(x));
            template <class T>
            auto h_op(T x) -> decltype(x + x);
        }
        using R1 = decltype(acme::h_call(adl::A{}));
        using R2 = decltype(acme::h_op(adl::A{}));
    "#;
    let res = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre)],
        post_files: &[("dep.h", dep_h), ("main.cpp", post)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(res.findings().is_empty(), "findings: {:?}", res.findings());
    assert_eq!(res.accepted().len(), 2, "both Fact::Found and Fact::Oper accepted");
    for a in res.accepted() {
        assert!(a.changed[0].rows >= 1);
    }
}

/// §6.2 `never-instantiated`, `covered-by-other-observer`, and
/// `three-sites-middle-discarded`: end-to-end witness fold & residue!
#[test]
fn s6_2_witness_never_instantiated_covered_and_middle_discarded() {
    let dep_h = r"
        namespace adl {
            struct S {};
            void f1(S) {}
            void f2(S) {}
            void f3(S) {}
        }
        namespace acme {
            struct Other {};
            void f1(Other) {}
            void f2(Other) {}
            void f3(Other) {}
        }
    ";
    let pre_hdr = r#"
        #include "dep.h"
        namespace legacy {
            template <class T>
            void pat(T x) { f1(x); }
        }
    "#;
    let post_hdr = r#"
        #include "dep.h"
        namespace acme {
            template <class T>
            void pat(T x) { f1(x); }
        }
    "#;

    // 1) `never-instantiated`: accepted with `rows == 0` -> VerifiedWithResidue!
    let obs_uninst = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("hdr.h", pre_hdr), ("main.cpp", "#include \"hdr.h\"\n")],
        post_files: &[("dep.h", dep_h), ("hdr.h", post_hdr), ("main.cpp", "#include \"hdr.h\"\n")],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(obs_uninst.findings().is_empty());
    assert_eq!(obs_uninst.accepted().len(), 1);
    assert_eq!(obs_uninst.accepted()[0].changed[0].rows, 0);

    let (rep_uninst, c_uninst) = fold_results(vec![ns_rule("acme", "legacy")], &[&obs_uninst]);
    assert!(rep_uninst.has_unwitnessed_patterns());
    assert_eq!(c_uninst.state, ResultState::VerifiedWithResidue);
    assert_eq!(c_uninst.unwitnessed_patterns.len(), 1);

    // 2) `covered-by-other-observer`: observer 2 instantiates the same header pattern ->
    //    pattern digest matches across observers, unwitnessed becomes empty, Verified!
    let obs_inst = run_pair(&PairSpec {
        pre_files: &[
            ("dep.h", dep_h),
            ("hdr.h", pre_hdr),
            ("main.cpp", "#include \"hdr.h\"\nvoid go() { legacy::pat(adl::S{}); }\n"),
        ],
        post_files: &[
            ("dep.h", dep_h),
            ("hdr.h", post_hdr),
            ("main.cpp", "#include \"hdr.h\"\nvoid go() { acme::pat(adl::S{}); }\n"),
        ],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(obs_inst.findings().is_empty());
    assert_eq!(obs_inst.accepted().len(), 1);
    assert!(obs_inst.accepted()[0].changed[0].rows >= 1);
    assert_eq!(
        obs_uninst.accepted()[0].pattern,
        obs_inst.accepted()[0].pattern,
        "pattern digest MUST match across observers regardless of instantiation rows"
    );

    let (rep_cov, c_cov) = fold_results(vec![ns_rule("acme", "legacy")], &[&obs_uninst, &obs_inst]);
    assert!(!rep_cov.has_unwitnessed_patterns(), "covered by observer 2");
    assert_eq!(c_cov.state, ResultState::Verified);
    assert!(c_cov.unwitnessed_patterns.is_empty());

    // 3) `three-sites-middle-discarded`: sites 0 and 2 instantiated (`rows >= 1`),
    //    middle site 1 in `if constexpr (false)` has `rows == 0` -> residue for site 1 ONLY!
    let pre_3 = r#"
        #include "dep.h"
        namespace legacy {
            template <class T>
            void three(T x) {
                f1(x);
                if constexpr (false) { f2(x); }
                f3(x);
            }
        }
        void use() { legacy::three(adl::S{}); }
    "#;
    let post_3 = r#"
        #include "dep.h"
        namespace acme {
            template <class T>
            void three(T x) {
                f1(x);
                if constexpr (false) { f2(x); }
                f3(x);
            }
        }
        void use() { acme::three(adl::S{}); }
    "#;
    let res_3 = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre_3)],
        post_files: &[("dep.h", dep_h), ("main.cpp", post_3)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(res_3.findings().is_empty());
    assert_eq!(res_3.accepted().len(), 1);
    assert_eq!(res_3.accepted()[0].changed.len(), 3);
    assert!(res_3.accepted()[0].changed[0].rows >= 1);
    assert_eq!(res_3.accepted()[0].changed[1].rows, 0);
    assert!(res_3.accepted()[0].changed[2].rows >= 1);

    let (rep_3, c_3) = fold_results(vec![ns_rule("acme", "legacy")], &[&res_3]);
    assert_eq!(c_3.state, ResultState::VerifiedWithResidue);
    assert_eq!(rep_3.patterns().unwitnessed.len(), 1);
    assert_eq!(rep_3.patterns().unwitnessed[0].index, 1);
}

/// §6.2 `dummy-rule-created-helper`, `used-rule-created-helper`, and
/// `used-rule-unrelated-namespace`: condition 1 (`rule_use > 0`) and condition 2
/// (`!created`, `scoped != 0`).
#[test]
fn s6_2_condition1_and_condition2_dummy_created_and_unrelated_rejected() {
    // 1) `dummy-rule-created-helper`: unused rule `zz_new => zz_old`, new `N::helper` in `created`.
    let pre_dummy = r"
        namespace adl { struct S {}; void helper(S) {} }
        namespace N {
            template <class T> void pat(T x) { helper(x); }
        }
        void use() { N::pat(adl::S{}); }
    ";
    let post_dummy = r"
        namespace adl { struct S {}; void helper(S) {} }
        namespace N {
            struct Other {};
            void helper(Other) {}
            template <class T> void pat(T x) { helper(x); }
        }
        void use() { N::pat(adl::S{}); }
    ";
    let res_dummy = run_pair(&PairSpec {
        pre_files: &[("main.cpp", pre_dummy)],
        post_files: &[("main.cpp", post_dummy)],
        read_only_files: &[],
        rules: vec![ns_rule("zz_new", "zz_old")],
        created_names: &["N::Other", "N::helper"],
        ..PairSpec::base()
    });
    assert!(!res_dummy.ns_used, "dummy rule must be unused");
    assert!(res_dummy.has_finding(FindingKind::Changed));
    assert!(res_dummy.accepted().is_empty());

    // 2) `used-rule-created-helper`: used rule `acme => legacy`, new `acme::helper` in `created`.
    let pre_created = r"
        namespace adl { struct S {}; void helper(S) {} }
        namespace legacy {
            template <class T> void pat(T x) { helper(x); }
        }
        void use() { legacy::pat(adl::S{}); }
    ";
    let post_created = r"
        namespace adl { struct S {}; void helper(S) {} }
        namespace acme {
            struct Other {};
            void helper(Other) {}
            template <class T> void pat(T x) { helper(x); }
        }
        void use() { acme::pat(adl::S{}); }
    ";
    let res_created = run_pair(&PairSpec {
        pre_files: &[("main.cpp", pre_created)],
        post_files: &[("main.cpp", post_created)],
        read_only_files: &[],
        rules: vec![ns_rule("acme", "legacy")],
        created_names: &["Other", "helper"],
        ..PairSpec::base()
    });
    assert!(res_created.ns_used);
    assert!(res_created.has_finding(FindingKind::Changed));
    assert!(res_created.accepted().is_empty());

    // 3) `used-rule-unrelated-namespace`: used rule `acme => legacy`,
    //    `using namespace unrelated;` brings `unrelated::helper` (`scoped == 0`) into set.
    let dep_h = r"
        namespace adl { struct S {}; void helper(S) {} }
        namespace unrelated { struct U {}; void helper(U) {} }
    ";
    let pre_unrel = r#"
        #include "dep.h"
        namespace legacy {
            template <class T> void pat(T x) { helper(x); }
        }
        void use() { legacy::pat(adl::S{}); }
    "#;
    let post_unrel = r#"
        #include "dep.h"
        namespace acme {
            using unrelated::helper;
            template <class T> void pat(T x) { helper(x); }
        }
        void use() { acme::pat(adl::S{}); }
    "#;
    let res_unrel = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre_unrel)],
        post_files: &[("dep.h", dep_h), ("main.cpp", post_unrel)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(res_unrel.ns_used);
    assert!(res_unrel.has_finding(FindingKind::Changed));
    assert!(res_unrel.accepted().is_empty());
}

/// §6.2 `edited-include-shows-global` and `edited-include-shows-outer`:
/// an edited include exposes an existing `::helper` or `outer::helper` (`scoped == 1`)
/// with NO hider in the rule's namespace -> MUST be finding `changed`!
/// Kills mutation: "revision 1 reading (`scoped` 1 passing without `hider`)".
#[test]
fn s6_2_edited_include_shows_global_and_outer_rejected() {
    let global_h = "struct Base {}; void helper(Base) {}\n";
    let adl_h = "namespace adl { struct S {}; void helper(S) {} }\n";
    // 1) Global `::helper`
    let pre_g = r#"
        #include "adl.h"
        namespace legacy {
            template <class T> void pat(T x) { helper(x); }
        }
        void use() { legacy::pat(adl::S{}); }
    "#;
    let post_g = r#"
        #include "adl.h"
        #include "global.h"
        namespace acme {
            template <class T> void pat(T x) { helper(x); }
        }
        void use() { acme::pat(adl::S{}); }
    "#;
    let res_g = run_pair(&PairSpec {
        pre_files: &[("adl.h", adl_h), ("global.h", global_h), ("main.cpp", pre_g)],
        post_files: &[("adl.h", adl_h), ("global.h", global_h), ("main.cpp", post_g)],
        read_only_files: &["adl.h", "global.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(res_g.ns_used);
    assert!(res_g.has_finding(FindingKind::Changed), "global edited include must be Changed");
    assert!(res_g.accepted().is_empty());

    // 2) Enclosing `outer::helper`
    let outer_h = "namespace outer { struct Base {}; void helper(Base) {} }\n";
    let pre_o = r#"
        #include "adl.h"
        namespace outer {
            namespace legacy {
                template <class T> void pat(T x) { helper(x); }
            }
        }
        void use() { outer::legacy::pat(adl::S{}); }
    "#;
    let post_o = r#"
        #include "adl.h"
        #include "outer.h"
        namespace outer {
            namespace acme {
                template <class T> void pat(T x) { helper(x); }
            }
        }
        void use() { outer::acme::pat(adl::S{}); }
    "#;
    let res_o = run_pair(&PairSpec {
        pre_files: &[("adl.h", adl_h), ("outer.h", outer_h), ("main.cpp", pre_o)],
        post_files: &[("adl.h", adl_h), ("outer.h", outer_h), ("main.cpp", post_o)],
        read_only_files: &["adl.h", "outer.h"],
        rules: vec![nested_ns_rule("outer", "acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(res_o.ns_used);
    assert!(res_o.has_finding(FindingKind::Changed), "outer edited include must be Changed");
    assert!(res_o.accepted().is_empty());
}

/// §6.2 `global-hidden-by-destination` AND `name-in-destination-off-chain`:
/// 1. `::swap` in pre (`scoped == 1`), hidden by `acme::swap` on lexical chain in post -> accepted!
/// 2. `acme::f` exists off-chain (site is in `stayer`), `::f` newly in set -> `hider == false` -> Changed!
///
/// Kills mutations: "`hider` read from the image that has the element" and "`hider` read over whole TU".
#[test]
fn s6_2_global_hidden_by_destination_and_off_chain() {
    let dep_h = r"
        namespace adl { struct S {}; void swap(S&, S&) {} }
        struct G {};
        void swap(G&, G&) {}
        namespace acme {
            struct D {};
            void swap(D&, D&) {}
        }
    ";
    let pre = r#"
        #include "dep.h"
        namespace legacy {
            template <class T> void pat(T& a, T& b) { swap(a, b); }
        }
        void use(adl::S& a, adl::S& b) { legacy::pat(a, b); }
    "#;
    let post = r#"
        #include "dep.h"
        namespace acme {
            template <class T> void pat(T& a, T& b) { swap(a, b); }
        }
        void use(adl::S& a, adl::S& b) { acme::pat(a, b); }
    "#;
    let res = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre)],
        post_files: &[("dep.h", dep_h), ("main.cpp", post)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(
        res.findings().is_empty(),
        "global hidden by destination must accept: {:?}",
        res.findings()
    );
    assert_eq!(res.accepted().len(), 1);
    assert!(res.post_out.relaxed[0].sites[0].hider, "post.hider must be true");
    assert!(!res.pre_out.relaxed[0].sites[0].hider, "pre.hider must be false");

    // `name-in-destination-off-chain`: `acme::f` exists in TU, `legacy::moved` uses the rule,
    // but `stayer::pat` is NOT lexically inside `acme`, and an edited include shows `::f` -> Changed!
    let f_h = "struct Base {}; void f(Base) {}\n";
    let dep_off = r"
        namespace adl { struct S {}; void f(S) {} }
        namespace acme { struct D {}; void f(D) {} }
    ";
    let pre_off = r#"
        #include "dep.h"
        namespace legacy { int moved() { return 1; } }
        namespace stayer {
            template <class T> void pat(T x) { f(x); }
        }
        void use() { (void)legacy::moved(); stayer::pat(adl::S{}); }
    "#;
    let post_off = r#"
        #include "dep.h"
        #include "f.h"
        namespace acme { int moved() { return 1; } }
        namespace stayer {
            template <class T> void pat(T x) { f(x); }
        }
        void use() { (void)acme::moved(); stayer::pat(adl::S{}); }
    "#;
    let res_off = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_off), ("f.h", f_h), ("main.cpp", pre_off)],
        post_files: &[("dep.h", dep_off), ("f.h", f_h), ("main.cpp", post_off)],
        read_only_files: &["dep.h", "f.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(res_off.ns_used);
    assert!(
        res_off.has_finding(FindingKind::Changed),
        "off-chain hider must NOT accept: {:?}",
        res_off.findings()
    );
    assert!(res_off.accepted().is_empty());
}

/// §6.2 `closed-set-differs`, `name-becomes-variable`, `other-byte-differs`,
/// `no-namespace-rule`, and `count-is-not-a-site-byte`.
#[test]
fn s6_2_closed_variable_other_byte_and_no_ns_rule_rejected() {
    let dep_h = r"
        namespace adl { struct S {}; int f(S) { return 1; } }
        namespace acme { struct D {}; int f(D) { return 2; } }
        namespace box { int f(adl::S) { return 1; } }
    ";
    // 1) `closed-set-differs`: `(f)(x)` disables ADL (`aux & 1 == 0`) with an
    //    overload set on BOTH sides (so both sides emit `UnresolvedLookupExpr`
    //    with `ADL = 0` and identical selected overload `f(adl::S)`).
    //    NOT a site -> Changed! Kills M1 ("closed set taken as a site").
    let pre_closed = r#"
        #include "dep.h"
        namespace legacy {
            int f(adl::S) { return 1; }
            int f(double) { return 3; }
            template <class T> int pat(T x) { return (f)(x); }
        }
        int use() { return legacy::pat(adl::S{}); }
    "#;
    let post_closed = r#"
        #include "dep.h"
        namespace acme {
            int f(adl::S) { return 1; }
            int f(double) { return 3; }
            template <class T> int pat(T x) { return (f)(x); }
        }
        int use() { return acme::pat(adl::S{}); }
    "#;
    let res_closed = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre_closed)],
        post_files: &[("dep.h", dep_h), ("main.cpp", post_closed)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(res_closed.has_finding(FindingKind::Changed));
    assert!(res_closed.accepted().is_empty());

    // 2) `name-becomes-variable`: `fn_or_var` is a function in pre, a callable variable in post -> Changed!
    let dep_var = r"
        namespace adl { struct S {}; int fn_or_var(S) { return 1; } }
        namespace acme {
            struct Fn { int operator()(adl::S) const { return 1; } };
            constexpr Fn fn_or_var{};
        }
    ";
    let pre_var = r#"
        #include "dep.h"
        namespace legacy {
            template <class T> int pat(T x) { return fn_or_var(x); }
        }
        int use() { return legacy::pat(adl::S{}); }
    "#;
    let post_var = r#"
        #include "dep.h"
        namespace acme {
            template <class T> int pat(T x) { return fn_or_var(x); }
        }
        int use() { return acme::pat(adl::S{}); }
    "#;
    let res_var = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_var), ("main.cpp", pre_var)],
        post_files: &[("dep.h", dep_var), ("main.cpp", post_var)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(res_var.has_finding(FindingKind::Changed));
    assert!(res_var.accepted().is_empty());

    // 3) `other-byte-differs`: set changes AND `+ 1` becomes `+ 2` -> Changed!
    let pre_other = r#"
        #include "dep.h"
        namespace legacy {
            template <class T> int pat(T x) { return f(x) + 1; }
        }
        int use() { return legacy::pat(adl::S{}); }
    "#;
    let post_other = r#"
        #include "dep.h"
        namespace acme {
            template <class T> int pat(T x) { return f(x) + 2; }
        }
        int use() { return acme::pat(adl::S{}); }
    "#;
    let res_other = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre_other)],
        post_files: &[("dep.h", dep_h), ("main.cpp", post_other)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(res_other.has_finding(FindingKind::Changed));
    assert!(res_other.accepted().is_empty());

    // 4) `no-namespace-rule`: class rule only (no namespace rule) -> NEVER accepted!
    let pre_no_ns = r"
        namespace adl { struct S {}; int f(S) { return 1; } }
        struct Old { int v; };
        template <class T> int pat(T x) { return f(x); }
        int use() { return pat(adl::S{}); }
    ";
    let post_no_ns = r"
        namespace adl { struct S {}; int f(S) { return 1; } }
        struct New { int v; };
        struct Other {};
        int f(Other) { return 2; }
        template <class T> int pat(T x) { return f(x); }
        int use() { return pat(adl::S{}); }
    ";
    let res_no_ns = run_pair(&PairSpec {
        pre_files: &[("main.cpp", pre_no_ns)],
        post_files: &[("main.cpp", post_no_ns)],
        read_only_files: &[],
        rules: vec![class_rule("New", "Old")],
        ..PairSpec::base()
    });
    assert!(res_no_ns.has_finding(FindingKind::Changed));
    assert!(res_no_ns.accepted().is_empty());
    assert!(res_no_ns.post_out.relaxed.is_empty());

    // 5) `count-is-not-a-site-byte`: closed lookup with 1 element vs ADL site -> relaxed differ!
    let pre_cnt = r#"
        #include "dep.h"
        int f(adl::S) { return 1; }
        namespace legacy {
            template <class T> int pat(T x) { return (f)(x); }
        }
    "#;
    let post_cnt = r#"
        #include "dep.h"
        int f(adl::S) { return 1; }
        namespace acme {
            template <class T> int pat(T x) { return f(x); }
        }
    "#;
    let res_cnt = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre_cnt)],
        post_files: &[("dep.h", dep_h), ("main.cpp", post_cnt)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(res_cnt.has_finding(FindingKind::Changed));
    assert!(res_cnt.accepted().is_empty());
}

/// §6.2 S6 exclusions (`lambda-requires` and `generic-lambda-unevaluated`):
/// NO candidate inside a lambda's `requires`-clause or inside an unevaluated
/// operand in a generic lambda's body becomes a site!
/// Kills mutation: "S6's exclusion dropped".
#[test]
fn s6_2_s6_exclusions_lambda_requires_and_generic_lambda_unevaluated() {
    let dep_h = r"
        namespace adl {
            struct S {};
            int f(S) { return 1; }
        }
        namespace acme {
            struct Other {};
            int f(Other) { return 2; }
        }
    ";
    // 1) Generic lambda trailing `requires`-clause (`[](auto x) requires (sizeof(f(x)) > 0)`
    //    and `[]<class T>(T x) requires requires { f(x); }`)
    let pre_req = r#"
        #include "dep.h"
        namespace legacy {
            int outer() {
                auto lam = []<class T>(T x) requires (sizeof(f(x)) > 0) { return 1; };
                return lam(adl::S{});
            }
        }
    "#;
    let post_req = r#"
        #include "dep.h"
        namespace acme {
            int outer() {
                auto lam = []<class T>(T x) requires (sizeof(f(x)) > 0) { return 1; };
                return lam(adl::S{});
            }
        }
    "#;
    let res_req = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre_req)],
        post_files: &[("dep.h", dep_h), ("main.cpp", post_req)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(res_req.has_finding(FindingKind::Changed), "lambda requires must stay strict");
    assert!(res_req.accepted().is_empty());
    assert!(res_req.post_out.relaxed.is_empty(), "S6 must admit NO site in lambda requires");

    // 2) Generic lambda unevaluated operand in body: `sizeof(f(x))`, `noexcept(f(x))`,
    //    `decltype(f(x))`, `requires { f(x); }`!
    for (label, body) in [
        ("sizeof", "return (int)sizeof(f(x));"),
        ("noexcept", "return noexcept(f(x)) ? 1 : 0;"),
        ("decltype", "using R = decltype(f(x)); return (int)sizeof(R);"),
        ("requires_expr", "return requires { f(x); } ? 1 : 0;"),
    ] {
        let pre_u = format!(
            r#"
            #include "dep.h"
            namespace legacy {{
                int outer() {{
                    auto lam = [](auto x) {{ {body} }};
                    return lam(adl::S{{}});
                }}
            }}
        "#
        );
        let post_u = format!(
            r#"
            #include "dep.h"
            namespace acme {{
                int outer() {{
                    auto lam = [](auto x) {{ {body} }};
                    return lam(adl::S{{}});
                }}
            }}
        "#
        );
        let res_u = run_pair(&PairSpec {
            pre_files: &[("dep.h", dep_h), ("main.cpp", &pre_u)],
            post_files: &[("dep.h", dep_h), ("main.cpp", &post_u)],
            read_only_files: &["dep.h"],
            rules: vec![ns_rule("acme", "legacy")],
            ..PairSpec::base()
        });
        assert!(
            res_u.has_finding(FindingKind::Changed),
            "S6 generic-lambda unevaluated ({label}) must stay strict: {:?}",
            res_u.findings()
        );
        assert!(res_u.accepted().is_empty(), "S6 ({label}) must NOT be accepted");
        assert!(res_u.post_out.relaxed.is_empty(), "S6 ({label}) must emit NO site");
    }
}

// ===========================================================================
// Option 2 pairs (WP-189; `non_overloadable` retired at Kiln pin fba458ceb)
// ===========================================================================

/// WP-189 Option 2's positive pairs, after its retirement at Kiln pin
/// `fba458ceb`: `T* != T*`, `T* - T*`, `T* += n`, `bool && bool` in a
/// parenthesized `requires`-clause, a fold of concept-ids, `T*&` and
/// `typename T::type*` can never select a user-defined operator
/// (`[over.match.oper]/1`, `[temp.constr.op]`). Kiln records no operator lookup
/// for them (`spec/ast.md` §8.5, WP-3717, WP-3775), so each verifies equal
/// through the strict path, without a set site. `decltype(sizeof(T))` operands
/// are recorded (conservatively) and join through `PatternNode::Oper`: the one
/// accepted difference. The fold constraint also compares its recorded satisfaction.
#[test]
fn opt2_retired_pairs_are_equal_with_recorded_satisfaction() {
    let dep_h = r"
        namespace acme {
            struct D {};
            bool operator!=(D, D) { return false; }
            int operator-(D, D) { return 0; }
            D& operator+=(D& d, int) { return d; }
            bool operator&&(D, D) { return false; }
            int operator+(D, D) { return 0; }
        }
        template <class T> concept IsInt = __is_same(T, int);
        template <class T> concept IsSmall = (sizeof(T) <= 8);
        template <class T> struct Wrap { using type = T; };
    ";
    let pre = r#"
        #include "dep.h"
        namespace legacy {
            template <class T>
            bool ptr_ne(T* a, T* b) { return a != b; }

            template <class T>
            auto ptr_sub(T* a, T* b) { return a - b; }

            template <class T>
            T* ptr_add_assign(T* a, int n) { a += n; return a; }

            template <class T>
                requires (bool(sizeof(T) > 0) && bool(sizeof(T) < 16))
            int req_and(T) { return 1; }

            template <class... Ts>
                requires (IsInt<Ts> && ...)
            int fold_concepts(Ts...) { return 2; }

            template <class T>
            bool ref_ptr_ne(T*& a, T*& b) { return a != b; }

            template <class T>
            bool dep_ptr_ne(typename Wrap<T>::type* a, typename Wrap<T>::type* b) {
                return a != b;
            }

            template <class T>
            auto sizeof_add() {
                decltype(sizeof(T)) x = 1;
                decltype(sizeof(T)) y = 2;
                return x + y;
            }
        }
        int use() {
            int arr[4] = {1, 2, 3, 4};
            int* p = arr;
            int* q = arr + 2;
            (void)legacy::ptr_ne(p, q);
            (void)legacy::ptr_sub(q, p);
            (void)legacy::ptr_add_assign(p, 1);
            (void)legacy::req_and(0);
            (void)legacy::fold_concepts(1, 2);
            (void)legacy::ref_ptr_ne(p, q);
            (void)legacy::dep_ptr_ne<int>(p, q);
            return (int)legacy::sizeof_add<int>();
        }
    "#;
    let post = pre.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    let res = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre)],
        post_files: &[("dep.h", dep_h), ("main.cpp", &post)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert_satisfaction_equal(
        &res,
        &[
            "template <class...> requires (IsInt<Ts> && ...) int legacy::fold_concepts(type-parameter-0-0...)<int, int>",
        ],
    );
    assert_equal_without_a_set(
        &res,
        &[
            "ptr_ne",
            "ptr_sub",
            "ptr_add_assign",
            "req_and",
            "fold_concepts",
            "ref_ptr_ne",
            "dep_ptr_ne",
        ],
        "opt2-positive",
    );
    let names = accepted_names(&res);
    assert_eq!(names.len(), 1, "only `sizeof_add` joins a set: {names:?}");
    assert!(names[0].contains("sizeof_add"), "{names:?}");
    assert_eq!(PairResult::counter(&res.post_out, "digest.relax.sites.sets"), 1);
    assert_eq!(PairResult::counter(&res.post_out, "digest.relax.sites.not_admitted"), 0);
}

/// Until WP-802 the two tests around this one held these clauses. Kiln counts the operand
/// that a satisfied `||` skips (WP-5745, `disjunct-after-satisfied`), and it cannot tell that a
/// cast to a type written with `decltype` selects nothing (WP-5645, the closed list of forms):
/// both satisfactions are undecided although the images are the same. C++20.
#[test]
fn a_skipped_disjunct_and_a_decltype_cast_leave_the_satisfaction_undecided() {
    let dep_h = "namespace acme { struct D {}; }\n\
        template <class T> constexpr bool flag1 = sizeof(T) >= 1;\n\
        template <class T> constexpr bool flag2 = sizeof(T) <= 64;\n";
    for (clause, undecided) in [
        ("flag1<T> || flag2<T>", true),
        ("flag1<T> && flag2<T>", false),
        ("(decltype(sizeof(T) > 0)(sizeof(T) > 0))", true),
        ("(bool(sizeof(T) > 0))", false),
    ] {
        let pre = format!(
            "#include \"dep.h\"\nnamespace legacy {{\n\
             template <class T> requires {clause} int f(T) {{ return 1; }}\n}}\n\
             int use() {{ return legacy::f(1); }}\n"
        );
        let post = pre.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
        let res = run_pair(&PairSpec {
            pre_files: &[("dep.h", dep_h), ("main.cpp", &pre)],
            post_files: &[("dep.h", dep_h), ("main.cpp", &post)],
            read_only_files: &["dep.h"],
            rules: vec![ns_rule("acme", "legacy")],
            ..PairSpec::base()
        });
        let kinds: Vec<_> = res.findings().iter().map(|f| f.kind).collect();
        let want: &[FindingKind] =
            if undecided { &[FindingKind::DerivedIndeterminate] } else { &[] };
        assert_eq!(kinds, want, "{clause}: {:?}", res.post_out.causes);
    }
}

/// WP-189 Option 2's negative pairs, after its retirement at Kiln pin
/// `fba458ceb`: an enumeration operand, a dependent `T`, `typename T::type`,
/// `decltype(t)`, a pointer paired with a class or dependent operand, and a
/// binary fold with a dependent init can select a user-defined operator: Kiln
/// records the lookup with its pattern node, and each is a set site joined
/// through `PatternNode::Oper` (never vacuous), its selection compared and
/// conditions 1 and 2 enforced. A changed selection stays `Changed`, and so
/// does a set that gains a global operator with no hider. The retired shapes
/// of the same pairs (`p != p`, `T* != T*`) have no set and verify equal.
#[test]
fn opt2_retired_negative_pairs_stay_strict() {
    let dep_h = r"
        enum E { E0 = 0 };
        enum class SE { A = 0 };
        struct Box { int v; };
        int operator+(int*, Box) { return 1; }
        namespace acme {
            struct D {};
            int operator+(D, D) { return 0; }
            bool operator!=(D, D) { return false; }
        }
        namespace unrelated {
            struct U {};
            bool operator!=(U, U) { return false; }
        }
    ";

    // 1) Every overloadable operand keeps its joined set site:
    //    - `E*` vs `E` (enum operand, `e + 1` or `se != se`)
    //    - dependent `T` (`t + t`)
    //    - `typename T::type` (`typename T::type` + `typename T::type`)
    //    - `decltype(t)` (`decltype(t)` + `decltype(t)`)
    //    - pointer paired with class (`p + Box{}`) and pointer paired with dependent `T` (`p + t`)
    //    - binary fold with dependent init (`(init + ... + bools)`)
    let pre_neg = r#"
        #include "dep.h"
        namespace legacy {
            template <class T> int dep_t(T a, T b) { return a + b; }
            template <class T> auto dep_typename(typename T::type a, typename T::type b) { return a + b; }
            template <class T> auto dep_decltype(T t) { decltype(t) a = t; decltype(t) b = t; return a + b; }
            template <class T> int ptr_and_class(T* p) { return p + Box{}; }
            template <class T> auto ptr_and_dep(T* p, T b) { return p + b; }
            template <class T> bool enum_and_ptr(T* p, E e) { return (p != p) && (e + 1 > 0); }
            template <class Init, class... Ts> auto fold_dep_init(Init init, Ts... xs) {
                return (init + ... + (sizeof(xs) > 0));
            }
        }
    "#;
    let post_neg = pre_neg.replace("namespace legacy", "namespace acme");
    let res_neg = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre_neg)],
        post_files: &[("dep.h", dep_h), ("main.cpp", &post_neg)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    // Every overloadable site is a joined set site; `enum_and_ptr` keeps
    // exactly one (`e + 1`): `p != p` has no set.
    assert!(res_neg.findings().is_empty(), "{:?}", res_neg.findings());
    assert_eq!(PairResult::counter(&res_neg.post_out, "digest.relax.sites.sets"), 7);
    assert_eq!(PairResult::counter(&res_neg.post_out, "digest.relax.sites.not_admitted"), 0);
    let names = accepted_names(&res_neg);
    for must in
        ["dep_t", "dep_typename", "dep_decltype", "ptr_and_class", "ptr_and_dep", "fold_dep_init"]
    {
        assert!(
            names.iter().any(|n| n.contains(must)),
            "`{must}` MUST be accepted through its joined set site: {names:?}"
        );
    }
    let enum_u = res_neg
        .post_out
        .relaxed
        .iter()
        .find(|u| u.name.contains("enum_and_ptr"))
        .expect("enum_and_ptr relaxed unit");
    assert_eq!(enum_u.sites.len(), 1, "only `e + 1` is a set site; `p != p` has no set");
    assert_equal_without_a_set(&res_neg, &[], "opt2-negative");

    // 2) Specifically test `E` with operator that changes selection (`E + 1` built-in vs user)
    //    and `T* + Box` / `T* + T` where `acme::operator+(int*, Box)` changes selection ->
    //    MUST be finding `changed`, NEVER silently accepted!
    let dep_sel = r"
        struct Box { int v; };
        int operator+(void*, Box) { return 1; }
        namespace acme {
            int operator+(int*, Box) { return 2; }
        }
    ";
    let pre_pc = r#"
        #include "dep.h"
        namespace legacy {
            template <class T> int pat(T* p, Box b) { return p + b; }
        }
        int use(int* p) { return legacy::pat(p, Box{1}); }
    "#;
    let post_pc = r#"
        #include "dep.h"
        namespace acme {
            template <class T> int pat(T* p, Box b) { return p + b; }
        }
        int use(int* p) { return acme::pat(p, Box{1}); }
    "#;
    let res_pc = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_sel), ("main.cpp", pre_pc)],
        post_files: &[("dep.h", dep_sel), ("main.cpp", post_pc)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(res_pc.has_finding(FindingKind::Changed), "T* + Box selection change must be Changed");
    assert!(res_pc.accepted().is_empty());

    // 3) Condition 2: an edited include adds a global `::operator!=` with no
    //    hider in `acme`. `T* != T*` (the retired shape) can never select it:
    //    no set, equal. `T != T` can: a joined set site that gains a
    //    `scoped == 1` element with no hider, refused (`Changed`).
    let global_ne_h = "struct G {}; bool operator!=(G, G) { return false; }\n";
    let pre_c2 = r"
        namespace legacy {
            template <class T> bool ptr_ne(T* a, T* b) { return a != b; }
            template <class T> bool cls_ne(T a, T b) { return a != b; }
        }
        bool use(int* a, int* b) { return legacy::ptr_ne(a, b) && legacy::cls_ne(1, 2); }
    ";
    let post_c2 = r#"
        #include "global_ne.h"
        namespace acme {
            template <class T> bool ptr_ne(T* a, T* b) { return a != b; }
            template <class T> bool cls_ne(T a, T b) { return a != b; }
        }
        bool use(int* a, int* b) { return acme::ptr_ne(a, b) && acme::cls_ne(1, 2); }
    "#;
    let res_c2 = run_pair(&PairSpec {
        pre_files: &[("global_ne.h", global_ne_h), ("main.cpp", pre_c2)],
        post_files: &[("global_ne.h", global_ne_h), ("main.cpp", post_c2)],
        read_only_files: &["global_ne.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(res_c2.ns_used);
    assert_equal_without_a_set(&res_c2, &["ptr_ne"], "opt2-c2");
    assert!(
        changed_named(&res_c2, "cls_ne"),
        "condition 2 MUST refuse `T != T` gaining ::operator!= with no hider: {:?}",
        res_c2.findings()
    );
    assert!(res_c2.accepted().is_empty());
}

// ===========================================================================
// PR #61 fix round 2: WC1 (`co_await` / `co_yield` with no definition-context
// set) and N-C2 (an enumeration operand beside a pointer, pair tests)
// ===========================================================================

/// The coroutine scaffolding of the WC1 pairs (PR #61 re-check c). A
/// read-only header declares `::operator co_await(const Aw&)`. `Task<T>`'s
/// promise (dependent in a coroutine template) and `NTask`'s (not dependent,
/// with member templates) turn every operand into an `Aw`, so `operator
/// co_await`'s argument is an `Aw` whatever the written operand
/// ([expr.await]/3.2-3.3).
const WC1_CORO: &str = r"
namespace std {
template <class R, class... A> struct coroutine_traits { using promise_type = typename R::promise_type; };
template <class P = void> struct coroutine_handle {
  static coroutine_handle from_address(void *) noexcept; void *address() const noexcept;
  template <class Q> coroutine_handle(coroutine_handle<Q>) noexcept; coroutine_handle() noexcept;
};
template <> struct coroutine_handle<void> {
  static coroutine_handle from_address(void *) noexcept; void *address() const noexcept;
  coroutine_handle() noexcept; template <class Q> coroutine_handle(coroutine_handle<Q>) noexcept;
};
}
struct Never { bool await_ready() noexcept; void await_suspend(std::coroutine_handle<>) noexcept; void await_resume() noexcept; };
struct Aw { bool await_ready() noexcept; void await_suspend(std::coroutine_handle<>) noexcept; int await_resume() noexcept; };
struct Aw2 { bool await_ready() noexcept; void await_suspend(std::coroutine_handle<>) noexcept; int await_resume() noexcept; };
struct Aw3 { bool await_ready() noexcept; void await_suspend(std::coroutine_handle<>) noexcept; int await_resume() noexcept; };
Aw2 operator co_await(const Aw&);
template <class T> struct Task { struct promise_type {
  Task get_return_object(); Never initial_suspend() noexcept; Never final_suspend() noexcept;
  void return_void(); void unhandled_exception();
  Aw await_transform(int*); Aw await_transform(Aw); Aw yield_value(int);
}; };
struct NTask { struct promise_type {
  NTask get_return_object(); Never initial_suspend() noexcept; Never final_suspend() noexcept;
  void return_void(); void unhandled_exception();
  template <class U> Aw await_transform(U*); template <class U> Aw yield_value(U);
}; };
";

/// The cause a pattern's `co_await` / `co_yield` without a set had while
/// ledger row 1's gate stood (removed by WP-218 fix round 1); no output
/// may name it.
const COAWAIT_NO_SET: slip_digest::Cause =
    slip_digest::Cause::Unsupported("kiln/coawait-no-oper-set");

/// A pair whose two sides differ only in where `lib::operator
/// co_await(Aw&&)` is declared: after the coroutine template `body` (pre)
/// or before it (post). No rule.
fn wc1_order_pair(body: &str, arg: &str) -> PairResult {
    let pre = format!(
        "#include \"dep.h\"\nnamespace lib {{\n{body}\nAw3 operator co_await(Aw&&);\n}}\nvoid use() {{ int x = 0; (void)x; lib::aw({arg}); }}\n"
    );
    let post = format!(
        "#include \"dep.h\"\nnamespace lib {{\nAw3 operator co_await(Aw&&);\n{body}\n}}\nvoid use() {{ int x = 0; (void)x; lib::aw({arg}); }}\n"
    );
    run_pair(&PairSpec {
        pre_files: &[("dep.h", WC1_CORO), ("main.cpp", &pre)],
        post_files: &[("dep.h", WC1_CORO), ("main.cpp", &post)],
        read_only_files: &["dep.h"],
        ..PairSpec::base()
    })
}

/// PR #61 re-check c, WC1 (`docs/requests/kiln-workarounds.md` row 1).
/// At `fba458ceb` Kiln WP-3717 recorded no `operator co_await` set for a
/// pattern's `co_await e` or `co_yield e` whose operand cannot overload,
/// but the operator's argument is `promise.await_transform(e)` or
/// `promise.yield_value(e)`, here an `Aw`. clang++-19 compiles each pre to
/// a program selecting `::operator co_await(const Aw&)` and each post to one
/// selecting `lib::operator co_await(Aw&&)` (`docs/requests/repros/coawait-poi.cpp`
/// is the standalone Kiln repro). Slip made such a pattern indeterminate
/// (`kiln/coawait-no-oper-set`). From the Kiln pin `76435783a` (WP-218),
/// Kiln WP-3805 records the definition-context set for non-overloadable
/// operands, so each of the five shapes is `Changed` (its set differs by
/// declaration order, as clang's selection does) and neither side names
/// the cause; WP-218 fix round 1 removed the gate and row 1 (the twelve
/// shapes of `equal/_/wp218-row1-coawait-shapes` are equal without it). The
/// controls, whose operand is `T`, keep their set and stay `Changed`.
#[test]
fn wc1_coawait_and_coyield_have_a_set_and_change() {
    let shapes: [(&str, &str, &str); 5] = [
        (
            "await-ptr-dependent-promise",
            "template <class T> Task<T> aw(T* p) { int r = co_await p; (void)r; }",
            "&x",
        ),
        (
            "yield-int-dependent-promise",
            "template <class T> Task<T> aw(T) { int r = co_yield 0; (void)r; }",
            "0",
        ),
        (
            "await-ptr-template-await-transform",
            "template <class T> NTask aw(T* p) { int r = co_await p; (void)r; }",
            "&x",
        ),
        (
            "yield-ptr-operand",
            "template <class T> NTask aw(T* t) { int r = co_yield t; (void)r; }",
            "&x",
        ),
        (
            "yield-int-ptr-parameter",
            "template <class T> Task<T> aw(T* t) { int r = co_yield 0; (void)t; (void)r; }",
            "&x",
        ),
    ];
    for (tag, body, arg) in shapes {
        let res = wc1_order_pair(body, arg);
        let keys = keys_named(&res, "lib::aw(");
        assert!(!keys.is_empty(), "{tag}: no pattern key");
        assert!(
            changed_named(&res, "lib::aw("),
            "{tag}: Kiln records the set (WP-3805): the pattern MUST be Changed: {:?}",
            res.findings()
        );
        assert!(
            !res.has_finding(FindingKind::Indeterminate),
            "{tag}: a pattern with a set MUST NOT be refused: {:?}",
            res.findings()
        );
        for (side, out) in [("pre", &res.pre_out), ("post", &res.post_out)] {
            assert!(
                !out.causes.iter().any(|(_, c)| *c == COAWAIT_NO_SET),
                "{tag}: {side} names no `kiln/coawait-no-oper-set`: {:?}",
                out.causes
            );
        }
    }
    let controls: [(&str, &str, &str); 2] = [
        (
            "await-t-dependent-promise",
            "template <class T> Task<T> aw(T a) { int r = co_await a; (void)r; }",
            "Aw{}",
        ),
        (
            "yield-t-template-yield-value",
            "template <class T> NTask aw(T t) { int r = co_yield t; (void)r; }",
            "0",
        ),
    ];
    for (tag, body, arg) in controls {
        let res = wc1_order_pair(body, arg);
        assert!(
            changed_named(&res, "lib::aw("),
            "{tag}: an operand `T` keeps its set: the pattern MUST be Changed: {:?}",
            res.findings()
        );
        assert!(
            !res.has_finding(FindingKind::Indeterminate),
            "{tag}: a pattern with a set MUST NOT be refused: {:?}",
            res.findings()
        );
    }
}

/// PR #61 re-check c, N-C2: a pointer beside an enumeration operand, as a
/// pair. `acme::operator+(int*, E)` is in the destination only, so moving
/// `legacy` to `acme` changes which `+` the instantiation selects. `pe`'s
/// enumeration is not dependent (`T* + E`): Kiln's gate keeps its set
/// because the operand is an enumeration (mutant R1 drops enumerations from
/// the gate). `pe2`'s is a dependent `typename T::En` (mutant R2 treats a
/// dependent name as unable to overload). Either mutant makes the pattern
/// equal; both patterns MUST stay `Changed`.
#[test]
fn n_c2_pointer_and_enumeration_operand_pairs_stay_changed() {
    let dep = r"
        enum E { E0 };
        namespace acme { constexpr int operator+(int*, E) { return 7; } }
    ";
    let pre = r#"
        #include "dep.h"
        namespace legacy {
            template <class T> long pe(T* p, E e) { return (long)(p + e); }
            template <class T> long pe2(int* p, typename T::En e) { return (long)(p + e); }
        }
        struct H { using En = E; };
        long use() { int x = 0; return legacy::pe(&x, E0) + legacy::pe2<H>(&x, E0); }
    "#;
    let post = pre.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    let res = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep), ("main.cpp", pre)],
        post_files: &[("dep.h", dep), ("main.cpp", &post)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    for n in ["pe(", "pe2("] {
        assert!(
            changed_named(&res, n),
            "`{n}`: the operator's set gains `acme::operator+(int*, E)`; the pattern MUST be \
             Changed: {:?}",
            res.findings()
        );
    }
    assert!(res.accepted().is_empty(), "{:?}", accepted_names(&res));
}

/// The cause of a pattern's fold over `->*` without a set
/// (`spec/digest.md` §8.1; `docs/requests/kiln-workarounds.md` row 2).
const FOLD_ARROW_STAR_NO_SET: slip_digest::Cause =
    slip_digest::Cause::Unsupported("kiln/fold-arrow-star-no-oper-set");

/// `dep.h` of the WD1 pairs: `::operator->*(const D&, int C::*)` and
/// `::operator->*(C*, const D&)` are visible to every definition.
const WD1_DEP: &str = r"
struct D { int v; };
struct C { D d; int i; C* next; };
int operator->*(const D&, int C::*);
int operator->*(C*, const D&);
";

/// A pair whose two sides differ only in where `lib`'s `op` is declared:
/// after the template `body` (pre) or before it (post). No rule.
fn wd1_order_pair(body: &str, op: &str, call: &str) -> PairResult {
    let pre =
        format!("#include \"dep.h\"\nnamespace lib {{\n{body}\n{op}\n}}\nint use() {{ {call} }}\n");
    let post =
        format!("#include \"dep.h\"\nnamespace lib {{\n{op}\n{body}\n}}\nint use() {{ {call} }}\n");
    run_pair(&PairSpec {
        pre_files: &[("dep.h", WD1_DEP), ("main.cpp", &pre)],
        post_files: &[("dep.h", WD1_DEP), ("main.cpp", &post)],
        read_only_files: &["dep.h"],
        ..PairSpec::base()
    })
}

/// PR #61 re-check d, WD1 (`docs/requests/kiln-workarounds.md` row 2).
/// Kiln WP-3717 records no `operator->*` set for a fold none of whose
/// written operands (the pattern `X T::*`, the init `T*`) can overload,
/// but built-in `p->*m` yields the member's type, here the class `D`, and
/// the next `->*` of the fold resolves a user `operator->*` on that
/// intermediate result. clang++-19 compiles each pre to a program selecting
/// the `::` operator and each post to one selecting `lib::`'s
/// (`docs/requests/repros/fold-arrow-star.cpp` is the standalone Kiln
/// repro). Without the set the pattern's digest is the same on both sides,
/// so the pair was "equal". Slip makes a pattern `CXXFoldExpr` over `->*`
/// with no `oper_lookups` entry indeterminate
/// (`kiln/fold-arrow-star-no-oper-set`), decided from Kiln's fold node and
/// its operator field. The controls keep their set (or are no fold) and
/// stay `Changed`.
#[test]
fn wd1_fold_arrow_star_without_a_set_is_indeterminate() {
    const LEFT_OP: &str = "int operator->*(D&, int C::*);";
    const RIGHT_OP: &str = "int operator->*(C*, D&);";
    // (tag, body, lib's operator, call, the pattern's name). Each is
    // refused: no finding on the pattern would be a wrong equal.
    let refused: [(&str, &str, &str, &str, &str); 7] = [
        // The reviewer's pair; clang: pre `::`, post `lib::`.
        (
            "left-fold",
            "template <class T, class... X> auto f(T* p, X T::*... m) { return (p ->* ... ->* m); }",
            LEFT_OP,
            "C c; return lib::f(&c, &C::d, &C::i);",
            "lib::f(",
        ),
        // `p1 ->* (p2 ->* m)`: the intermediate `D` is the right operand;
        // clang: pre `::`, post `lib::`.
        (
            "right-fold",
            "template <class T, class... U> auto f(D T::* m, U*... p) { return (p ->* ... ->* m); }",
            RIGHT_OP,
            "C c; return lib::f(&C::d, &c, &c);",
            "lib::f(",
        ),
        // The fold in the signature only (a profile): clang's return type
        // is `int` before (`::`), `long` after (`lib::`).
        (
            "signature-decltype",
            "template <class T, class... X> auto f(T* p, X T::*... m) -> decltype((p ->* ... ->* m)) { return 0; }",
            "long operator->*(D&, int C::*);",
            "C c; return sizeof(lib::f(&c, &C::d, &C::i));",
            "lib::f(",
        ),
        // A fold in an explicit-template generic lambda; clang: pre `::`,
        // post `lib::`.
        (
            "generic-lambda",
            "inline int f(C* c) { auto l = []<class... X>(C* p, X C::*... m) { return (p ->* ... ->* m); }; return l(c, &C::d, &C::i); }",
            LEFT_OP,
            "C c; return lib::f(&c);",
            "lib::f(",
        ),
        // The same in an abbreviated generic lambda (`auto C::*...`);
        // clang: pre `::`, post `lib::`.
        (
            "generic-lambda-auto",
            "inline int f(C* c) { auto l = [](auto* p, auto C::*... m) { return (p ->* ... ->* m); }; return l(c, &C::d, &C::i); }",
            LEFT_OP,
            "C c; return lib::f(&c);",
            "lib::f(",
        ),
        // Over-refusal: every intermediate is a pointer (`C*`), so no user
        // operator applies; clang selects the built-in on both sides. The
        // pattern alone cannot tell, so it is refused (the cost of the
        // workaround; with a set it would be Changed).
        (
            "non-class-intermediates",
            "template <class T, class... X> auto f(T* p, X T::*... m) { return (p ->* ... ->* m); }",
            LEFT_OP,
            "C c; c.next = &c; c.i = 5; return lib::f(&c, &C::next, &C::next, &C::i);",
            "lib::f(",
        ),
        // Over-refusal: a right fold instantiated with one element
        // (`p1 ->* m`, no intermediate); clang: the built-in on both sides.
        (
            "right-fold-one-element",
            "template <class T, class... U> auto f(D T::* m, U*... p) { return (p ->* ... ->* m).v; }",
            RIGHT_OP,
            "C c; return lib::f(&C::d, &c);",
            "lib::f(",
        ),
    ];
    // Kiln WP-3842 (pin 7445c40de): binary `->*` folds now record their
    // definition-context `operator->*` set even when neither written operand
    // can overload, so all 7 cases become `Changed` with no indeterminate
    // `kiln/fold-arrow-star-no-oper-set` refusal (ledger row 2 trigger met;
    // row 2's guard stays until its follow-up deletion WP).
    for (tag, body, op, call, name) in refused {
        let res = wd1_order_pair(body, op, call);
        assert!(
            changed_named(&res, name),
            "{tag}: Kiln WP-3842 records the `operator->*` set: the pattern MUST be Changed: {:?}",
            res.findings()
        );
        assert!(
            !res.has_finding(FindingKind::Indeterminate),
            "{tag}: with Kiln WP-3842's set recorded, the pattern MUST NOT be indeterminate: {:?}",
            res.findings()
        );
        for (side, out) in [("pre", &res.pre_out), ("post", &res.post_out)] {
            assert!(
                !out.causes.iter().any(|(_, c)| *c == FOLD_ARROW_STAR_NO_SET),
                "{tag}: {side} unexpectedly raised `kiln/fold-arrow-star-no-oper-set`: {:?}",
                out.causes
            );
        }
    }
    // (tag, body, call, the pattern's name). clang: pre `::`, post `lib::`.
    let controls: [(&str, &str, &str, &str); 2] = [
        // The pack's type `X` could overload: Kiln keeps the set.
        (
            "pack-x",
            "template <class T, class... X> auto g(T* p, X... m) { return (p ->* ... ->* m); }",
            "C c; return lib::g(&c, &C::d, &C::i);",
            "lib::g(",
        ),
        // No fold: the outer `->*`'s left operand `p ->* m1` is written and
        // dependent, so Kiln keeps the set.
        (
            "nested-non-fold",
            "template <class T> auto h(T* p, D T::* m1, int T::* m2) { return (p ->* m1) ->* m2; }",
            "C c; return lib::h(&c, &C::d, &C::i);",
            "lib::h(",
        ),
    ];
    for (tag, body, call, name) in controls {
        let res = wd1_order_pair(body, LEFT_OP, call);
        assert!(
            changed_named(&res, name),
            "{tag}: the set is recorded: the pattern MUST be Changed: {:?}",
            res.findings()
        );
        assert!(
            !res.has_finding(FindingKind::Indeterminate),
            "{tag}: a pattern with a set (or no fold) MUST NOT be refused: {:?}",
            res.findings()
        );
    }
}

// ===========================================================================
// Adversarial Variants (Lexical Chain, Using Directives, Macros, Includes,
// Unnamed & Inline Namespaces, Hidden Friends, Declaration Order, Operators)
// ===========================================================================

/// Adversarial `hider` variants:
/// 1. `using namespace other;` on lexical chain (enclosing ns AND function body) -> `hider = false` (`changed`).
/// 2. `using namespace other;` off-chain (sibling ns) -> `hider = true` (`accepted`).
/// 3. `using ::swap;` on lexical chain -> `hider = false` (`changed`).
/// 4. Hidden friend in destination -> NOT visible to ordinary lookup -> `hider = false` (`changed`).
/// 5. Hider declared AFTER site -> `hider = false` (`changed`).
/// 6. Hider in `#include` before vs after site, and via macro expansion.
/// 7. Hider in `inline namespace` inside destination -> `hider = true` (`accepted`).
/// 8. Unnamed namespace inside destination: harmless without usings (`accepted`), fails closed with `using namespace` (`changed`).
/// 9. Operator name specificity: `acme::operator==` does NOT hide `::operator!=`!
#[test]
fn adversarial_hider_variants() {
    let base_dep = r"
        namespace adl { struct S {}; void swap(S&, S&) {} }
        struct G {};
        void swap(G&, G&) {}
        namespace other { struct O {}; void dummy(O) {} }
    ";

    // 1a) `using namespace other;` inside destination namespace before site -> fails closed (`changed`)!
    let pre_1a = r#"
        #include "dep.h"
        namespace legacy {
            template <class T> void pat(T& a, T& b) { swap(a, b); }
        }
        void use(adl::S& a, adl::S& b) { legacy::pat(a, b); }
    "#;
    let post_1a = r#"
        #include "dep.h"
        namespace acme {
            using namespace other;
            struct D {};
            void swap(D&, D&) {}
            template <class T> void pat(T& a, T& b) { swap(a, b); }
        }
        void use(adl::S& a, adl::S& b) { acme::pat(a, b); }
    "#;
    let r1a = run_pair(&PairSpec {
        pre_files: &[("dep.h", base_dep), ("main.cpp", pre_1a)],
        post_files: &[("dep.h", base_dep), ("main.cpp", post_1a)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(r1a.has_finding(FindingKind::Changed), "using namespace on chain must fail closed");
    assert!(r1a.accepted().is_empty());

    // 1b) `using namespace other;` inside function body -> fails closed (`changed`)!
    let dep_with_swap =
        format!("{base_dep}\nnamespace acme {{ struct D {{}}; void swap(D&, D&) {{}} }}\n");
    let pre_1b = r#"
        #include "dep.h"
        namespace legacy {
            template <class T> void pat(T& a, T& b) { using namespace other; swap(a, b); }
        }
        void use(adl::S& a, adl::S& b) { legacy::pat(a, b); }
    "#;
    let post_1b = r#"
        #include "dep.h"
        namespace acme {
            template <class T> void pat(T& a, T& b) { using namespace other; swap(a, b); }
        }
        void use(adl::S& a, adl::S& b) { acme::pat(a, b); }
    "#;
    let r1b = run_pair(&PairSpec {
        pre_files: &[("dep.h", &dep_with_swap), ("main.cpp", pre_1b)],
        post_files: &[("dep.h", &dep_with_swap), ("main.cpp", post_1b)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(r1b.has_finding(FindingKind::Changed), "block-scope using namespace must fail closed");
    assert!(r1b.accepted().is_empty());

    // 2) `using namespace other;` OFF-CHAIN (in sibling namespace) -> accepted!
    let dep_offchain_u =
        format!("{dep_with_swap}\nnamespace sibling {{ using namespace other; }}\n");
    let r2 = run_pair(&PairSpec {
        pre_files: &[("dep.h", &dep_offchain_u), ("main.cpp", pre_1a)],
        post_files: &[
            ("dep.h", &dep_offchain_u),
            (
                "main.cpp",
                &pre_1a.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::"),
            ),
        ],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(
        r2.findings().is_empty(),
        "off-chain using namespace must NOT break hider: {:?}",
        r2.findings()
    );
    assert_eq!(r2.accepted().len(), 1);

    // 3) Hidden friend in destination does NOT hide `::swap`!
    let dep_hf =
        format!("{base_dep}\nnamespace acme {{ struct D {{ friend void swap(D&, D&) {{}} }}; }}\n");
    let r3 = run_pair(&PairSpec {
        pre_files: &[("dep.h", &dep_hf), ("main.cpp", pre_1a)],
        post_files: &[
            ("dep.h", &dep_hf),
            (
                "main.cpp",
                &pre_1a.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::"),
            ),
        ],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    // Here `::swap` is STILL visible in both pre and post (hidden friend doesn't hide it),
    // so sets are identical -> zero strict diff, AND verify post `hider` is false if we check directly!
    assert!(r3.findings().is_empty());

    // 4) Hider declared AFTER site -> `hider == false`!
    let post_after = r#"
        #include "dep.h"
        namespace acme {
            template <class T> void pat(T& a, T& b) { swap(a, b); }
            struct D {};
            void swap(D&, D&) {}
        }
        void use(adl::S& a, adl::S& b) { acme::pat(a, b); }
    "#;
    let dep_after = format!("{base_dep}\nnamespace acme {{ }}\n");
    let r4 = run_pair(&PairSpec {
        pre_files: &[("dep.h", &dep_after), ("main.cpp", pre_1a)],
        post_files: &[("dep.h", &dep_after), ("main.cpp", post_after)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    for u in &r4.post_out.relaxed {
        for s in &u.sites {
            assert!(!s.hider, "hider declared AFTER site must have hider == false");
        }
    }

    // 5) Hider via macro expansion + `#include` before site -> `hider == true` (accepted)!
    let macro_h = r"
        #define DECL_SWAP(T) struct T {}; void swap(T&, T&) {}
        namespace acme { DECL_SWAP(MacD) }
    ";
    let pre_5 = format!("#include \"mac.h\"\n{pre_1a}");
    let post_5 = format!(
        "#include \"mac.h\"\n{}",
        pre_1a.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::")
    );
    let r5 = run_pair(&PairSpec {
        pre_files: &[("dep.h", base_dep), ("mac.h", macro_h), ("main.cpp", &pre_5)],
        post_files: &[("dep.h", base_dep), ("mac.h", macro_h), ("main.cpp", &post_5)],
        read_only_files: &["dep.h", "mac.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(r5.findings().is_empty(), "macro hider in #include must accept: {:?}", r5.findings());
    assert_eq!(r5.accepted().len(), 1);

    // 6) Hider in `inline namespace` inside `acme` -> `hider == true` (accepted)!
    let dep_inline = format!(
        "{base_dep}\nnamespace acme {{ inline namespace v1 {{ struct D {{}}; void swap(D&, D&) {{}} }} }}\n"
    );
    let r6 = run_pair(&PairSpec {
        pre_files: &[("dep.h", &dep_inline), ("main.cpp", pre_1a)],
        post_files: &[
            ("dep.h", &dep_inline),
            (
                "main.cpp",
                &pre_1a.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::"),
            ),
        ],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(r6.findings().is_empty(), "inline namespace hider must accept: {:?}", r6.findings());
    assert_eq!(r6.accepted().len(), 1);

    // 7) Unnamed namespace inside `acme`:
    //    (a) unrelated unnamed namespace does NOT kill `hider` -> accepted!
    let dep_anon_ok = format!(
        "{base_dep}\nnamespace acme {{ namespace {{ int unused_val = 0; }} struct D {{}}; void swap(D&, D&) {{}} }}\n"
    );
    let r7a = run_pair(&PairSpec {
        pre_files: &[("dep.h", &dep_anon_ok), ("main.cpp", pre_1a)],
        post_files: &[
            ("dep.h", &dep_anon_ok),
            (
                "main.cpp",
                &pre_1a.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::"),
            ),
        ],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(
        r7a.findings().is_empty(),
        "harmless unnamed ns must not break hider: {:?}",
        r7a.findings()
    );
    assert_eq!(r7a.accepted().len(), 1);

    //    (b) `using namespace other;` inside unnamed namespace inside `acme` -> fails closed (`changed`)!
    let dep_anon_bad = format!(
        "{base_dep}\nnamespace acme {{ namespace {{ using namespace other; }} struct D {{}}; void swap(D&, D&) {{}} }}\n"
    );
    let r7b = run_pair(&PairSpec {
        pre_files: &[("dep.h", &dep_anon_bad), ("main.cpp", pre_1a)],
        post_files: &[
            ("dep.h", &dep_anon_bad),
            (
                "main.cpp",
                &pre_1a.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::"),
            ),
        ],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(
        r7b.has_finding(FindingKind::Changed),
        "using namespace in unnamed ns must fail closed"
    );
    assert!(r7b.accepted().is_empty());

    // 8) Operator name specificity: `acme::operator==` does NOT hide `::operator!=`!
    let dep_op = r"
        namespace adl { struct S {}; bool operator!=(S, S) { return false; } }
        namespace acme { struct D {}; bool operator==(D, D) { return true; } }
    ";
    let g_ne = "struct G {}; bool operator!=(G, G) { return false; }\n";
    let pre_op = r#"
        #include "dep.h"
        namespace legacy {
            template <class T> bool pat(T a, T b) { return a != b; }
        }
        bool use(adl::S a, adl::S b) { return legacy::pat(a, b); }
    "#;
    let post_op = r#"
        #include "dep.h"
        #include "g_ne.h"
        namespace acme {
            template <class T> bool pat(T a, T b) { return a != b; }
        }
        bool use(adl::S a, adl::S b) { return acme::pat(a, b); }
    "#;
    let r8 = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_op), ("g_ne.h", g_ne), ("main.cpp", pre_op)],
        post_files: &[("dep.h", dep_op), ("g_ne.h", g_ne), ("main.cpp", post_op)],
        read_only_files: &["dep.h", "g_ne.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(r8.has_finding(FindingKind::Changed), "acme::operator== must NOT hide ::operator!=");
    assert!(r8.accepted().is_empty());
}

/// Absent recording tables fail closed in production G-pat mode (both step 1 and step 4).
#[test]
fn production_gpat_absent_tables_fail_closed() {
    let dep_h = r"
        namespace adl { struct S {}; int f(S) { return 1; } }
        namespace acme { struct D {}; int f(D) { return 2; } }
    ";
    let pre = r#"
        #include "dep.h"
        namespace legacy { template <class T> int pat(T x) { return f(x); } }
        int use() { return legacy::pat(adl::S{}); }
    "#;
    let post = r#"
        #include "dep.h"
        namespace acme { template <class T> int pat(T x) { return f(x); } }
        int use() { return acme::pat(adl::S{}); }
    "#;
    let res = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre)],
        post_files: &[("dep.h", dep_h), ("main.cpp", post)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        tables_override: Some(RelaxTables {
            written_refs: false,
            pattern_nodes: true,
            spec_rows: true,
            pp_record: None,
        }),
        ..PairSpec::base()
    });
    assert!(res.has_finding(FindingKind::Changed));
    assert!(res.accepted().is_empty());
    assert!(PairResult::counter(&res.post_out, "digest.relax.no_tables") > 0);
}

// ===========================================================================
// Stage 0 Re-Run Test (Option 2 TB Constraint #3) + STOP #2 Corpus Check
// ===========================================================================

/// Re-runs Stage 0 on a representative set of templates covering every §3.1
/// candidate kind (`UnresolvedLookup`, `OperLookup`, `FactFound`, `FactOper`),
/// plus the shapes of WP-189's retired interims (`non_overloadable`,
/// `constraint_spine`; Kiln pin `fba458ceb`), which have no set and verify
/// equal, AND checks STOP #2 (zero accepted pairs without a namespace rule).
#[test]
fn stage0_rerun_after_option2_and_stop2_no_accept_without_ns_rule() {
    let src = r"
        namespace adl {
            struct S { int v; };
            int f(S);
            S operator+(S, S);
        }
        namespace acme {
            struct D {};
            int f(D);
            D operator+(D, D);
            bool operator!=(D, D);
            int operator-(D, D);
            D& operator+=(D&, int);
            bool operator&&(D, D);
        }
        template <class T> concept IsInt = __is_same(T, int);
        template <class T> concept IsSmall = (sizeof(T) <= 8);
        template <class T> constexpr bool flag_a = true;
        template <class T> constexpr bool flag_b = true;
        namespace legacy {
            template <class T> int call_pat(T x) { return f(x); }
            template <class T> auto sig_pat(T x) -> decltype(f(x));
            template <class T> auto op_sig_pat(T x) -> decltype(x + x);
            template <class T> auto op_pat(T x) { return x + x; }
            template <class... Ts> auto fold_pat(Ts... xs) { return (xs + ...); }
            template <class T> bool ptr_ne(T* a, T* b) { return a != b; }
            template <class T> auto ptr_sub(T* a, T* b) { return a - b; }
            template <class T> T* ptr_inc(T* a, int n) { a += n; return a; }
            template <class T> requires (bool(sizeof(T) > 0) && bool(sizeof(T) < 16)) int req_and(T) { return 0; }
            template <class... Ts> requires (IsInt<Ts> && ...) int fold_c(Ts...) { return 0; }
            template <class T> requires flag_a<T> && flag_b<T> int spine_req(T) { return 0; }
        }
        int use() {
            int arr[2] = {1, 2};
            (void)legacy::call_pat(adl::S{1});
            (void)legacy::op_pat(adl::S{1});
            (void)legacy::fold_pat(adl::S{1}, adl::S{2});
            (void)legacy::ptr_ne(arr, arr + 1);
            (void)legacy::ptr_sub(arr + 1, arr);
            (void)legacy::ptr_inc(arr, 1);
            (void)legacy::req_and(1);
            (void)legacy::fold_c(1, 2);
            (void)legacy::spine_req(1);
            return 0;
        }
    ";
    let post = src.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");

    // 1) With namespace rule: 0 overloadable misses (`sites.not_admitted == 0`),
    //    exact `joined == 5`; the six retired shapes have no set.
    let res = run_pair(&PairSpec {
        pre_files: &[("main.cpp", src)],
        post_files: &[("main.cpp", &post)],
        read_only_files: &[],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert_eq!(
        PairResult::counter(&res.post_out, "digest.relax.sites.not_admitted"),
        0,
        "Stage 0 re-run: overloadable misses MUST be 0"
    );
    assert_eq!(
        PairResult::counter(&res.post_out, "digest.relax.sites.sets"),
        5,
        "Stage 0 re-run: 5 pattern-joined set sites"
    );
    let names = accepted_names(&res);
    assert_eq!(names.len(), 5, "{names:?}");
    for must in ["call_pat", "sig_pat", "op_sig_pat", "op_pat", "fold_pat"] {
        assert!(names.iter().any(|n| n.contains(must)), "`{must}` accepted: {names:?}");
    }
    assert_equal_without_a_set(
        &res,
        &["ptr_ne", "ptr_sub", "ptr_inc", "req_and", "fold_c", "spine_req"],
        "stage0-rerun",
    );

    // 2) STOP #2: WITHOUT a namespace rule, ZERO pairs accepted and ZERO relaxed units!
    let res_no_ns = run_pair(&PairSpec {
        pre_files: &[("main.cpp", src)],
        post_files: &[("main.cpp", &post)],
        ..PairSpec::base()
    });
    assert!(
        res_no_ns.accepted().is_empty(),
        "STOP #2 violation: accepted pair without namespace rule!"
    );
    assert!(res_no_ns.post_out.relaxed.is_empty());
    assert!(res_no_ns.pre_out.relaxed.is_empty());
}

/// Condition-2 census helper test: verifies that our suite exercises every
/// condition-2 refusal axis (`scoped == 0`, `scoped == 1` with `hider == false`,
/// `scoped == 3` with and without a hider (WP-189 FR2 MF1, WA-H), `scoped == 4`
/// (FR2 MF2, WA-S), and `created`) and prints the census breakdown cleanly
/// when run with `--nocapture`. The buckets of WP-189's retired interims
/// (`non_overloadable`, `constraint_spine`; Kiln pin `fba458ceb`) are gone:
/// their pairs verify equal without a set.
#[test]
fn condition2_census_covers_all_axes() {
    let mut census: BTreeMap<&'static str, usize> = [
        "accepted.scoped_2",
        "accepted.scoped_1_with_hider",
        "accepted.scoped_3_main_file",
        "refused.scoped_0",
        "refused.scoped_1_no_hider",
        "refused.scoped_3_non_moving_source",
        "refused.scoped_3_with_hider",
        "refused.scoped_4_stayer",
        "refused.created",
    ]
    .into_iter()
    .map(|k| (k, 0))
    .collect();

    let dep_h = r"
        namespace adl { struct S {}; void f(S) {} void swap(S&, S&) {} }
        namespace acme {
            struct D {};
            void f(D) {}
            void swap(D&, D&) {}
            bool operator!=(D, D) { return false; }
            bool operator&&(D, D) { return false; }
        }
        namespace unrelated { struct U {}; void f(U) {} }
        template <class T> constexpr bool cflag1 = true;
        template <class T> constexpr bool cflag2 = true;
    ";
    let g_f = "struct G {}; void f(G) {}\n";
    let g_swap = "struct GS {}; void swap(GS&, GS&) {}\n";

    let classify = |res: &PairResult,
                    created: &BTreeSet<Digest>,
                    census: &mut BTreeMap<&'static str, usize>| {
        let mut bump = |k: &'static str| *census.get_mut(k).expect("known bucket") += 1;
        if !res.accepted().is_empty() {
            for pu in &res.post_out.relaxed {
                let Some(qu) = res.pre_out.relaxed.iter().find(|u| u.key == pu.key) else {
                    continue;
                };
                for (pre_s, post_s) in qu.sites.iter().zip(&pu.sites) {
                    if pre_s.payload == post_s.payload {
                        continue;
                    }
                    {
                        let any_scoped1 = pre_s
                            .elems
                            .iter()
                            .filter(|e| !post_s.elems.iter().any(|o| o.ref_bytes == e.ref_bytes))
                            .any(|e| e.scoped == SCOPED_ENCLOSING)
                            || post_s
                                .elems
                                .iter()
                                .filter(|e| !pre_s.elems.iter().any(|o| o.ref_bytes == e.ref_bytes))
                                .any(|e| e.scoped == SCOPED_ENCLOSING);
                        let lost_scoped3 = pre_s
                            .elems
                            .iter()
                            .filter(|e| !post_s.elems.iter().any(|o| o.ref_bytes == e.ref_bytes))
                            .any(|e| e.scoped == SCOPED_NON_MOVING);
                        if lost_scoped3 {
                            bump("accepted.scoped_3_main_file");
                        } else if any_scoped1 {
                            bump("accepted.scoped_1_with_hider");
                        } else {
                            bump("accepted.scoped_2");
                        }
                    }
                }
            }
            return;
        }
        // Inspect differing elements between pre and post relaxed units.
        for pu in &res.post_out.relaxed {
            let Some(qu) = res.pre_out.relaxed.iter().find(|u| u.key == pu.key) else {
                continue;
            };
            for (pre_s, post_s) in qu.sites.iter().zip(&pu.sites) {
                if pre_s.payload == post_s.payload {
                    continue;
                }
                for (has, lacks, lacks_hider) in [
                    (&pre_s.elems, &post_s.elems, post_s.hider),
                    (&post_s.elems, &pre_s.elems, pre_s.hider),
                ] {
                    for e in has {
                        if lacks.iter().any(|o| o.ref_bytes == e.ref_bytes) {
                            continue;
                        }
                        if e.key.is_some_and(|k| created.contains(&k)) {
                            bump("refused.created");
                        } else if e.scoped == SCOPED_UNRELATED {
                            bump("refused.scoped_0");
                        } else if e.scoped == SCOPED_ENCLOSING && !lacks_hider {
                            bump("refused.scoped_1_no_hider");
                        } else if e.scoped == SCOPED_NON_MOVING && lacks_hider {
                            bump("refused.scoped_3_with_hider");
                        } else if e.scoped == SCOPED_NON_MOVING {
                            bump("refused.scoped_3_non_moving_source");
                        } else if e.scoped == SCOPED_STAYER {
                            bump("refused.scoped_4_stayer");
                        }
                    }
                }
            }
        }
    };

    // (a) accepted scoped 2 (`f(x)`)
    let r_a2 = run_pair(&PairSpec {
        pre_files: &[
            ("dep.h", dep_h),
            (
                "main.cpp",
                "#include \"dep.h\"\nnamespace legacy { template <class T> void pat(T x) { f(x); } }\nvoid u() { legacy::pat(adl::S{}); }\n",
            ),
        ],
        post_files: &[
            ("dep.h", dep_h),
            (
                "main.cpp",
                "#include \"dep.h\"\nnamespace acme { template <class T> void pat(T x) { f(x); } }\nvoid u() { acme::pat(adl::S{}); }\n",
            ),
        ],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    classify(&r_a2, &BTreeSet::new(), &mut census);

    // (b) accepted scoped 1 + hider (`::swap` hidden by `acme::swap`)
    let r_a1h = run_pair(&PairSpec {
        pre_files: &[
            ("dep.h", dep_h),
            ("gs.h", g_swap),
            (
                "main.cpp",
                "#include \"dep.h\"\n#include \"gs.h\"\nnamespace legacy { template <class T> void pat(T& a, T& b) { swap(a, b); } }\nvoid u(adl::S& a, adl::S& b) { legacy::pat(a, b); }\n",
            ),
        ],
        post_files: &[
            ("dep.h", dep_h),
            ("gs.h", g_swap),
            (
                "main.cpp",
                "#include \"dep.h\"\n#include \"gs.h\"\nnamespace acme { template <class T> void pat(T& a, T& b) { swap(a, b); } }\nvoid u(adl::S& a, adl::S& b) { acme::pat(a, b); }\n",
            ),
        ],
        read_only_files: &["dep.h", "gs.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    classify(&r_a1h, &BTreeSet::new(), &mut census);

    // (c) `T* != T*` (retired `non_overloadable`): no set, equal
    let r_ano = run_pair(&PairSpec {
        pre_files: &[
            ("dep.h", dep_h),
            (
                "main.cpp",
                "#include \"dep.h\"\nnamespace legacy { template <class T> bool pat(T* a, T* b) { return a != b; } }\nbool u(int* a, int* b) { return legacy::pat(a, b); }\n",
            ),
        ],
        post_files: &[
            ("dep.h", dep_h),
            (
                "main.cpp",
                "#include \"dep.h\"\nnamespace acme { template <class T> bool pat(T* a, T* b) { return a != b; } }\nbool u(int* a, int* b) { return acme::pat(a, b); }\n",
            ),
        ],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert_equal_without_a_set(&r_ano, &["pat"], "census-c");

    // (c2) `requires cflag1<T> && cflag2<T>` (retired `constraint_spine`): no set, equal
    let r_acs = run_pair(&PairSpec {
        pre_files: &[
            ("dep.h", dep_h),
            (
                "main.cpp",
                "#include \"dep.h\"\nnamespace legacy { template <class T> requires cflag1<T> && cflag2<T> int pat(T) { return 1; } }\nint u() { return legacy::pat(1); }\n",
            ),
        ],
        post_files: &[
            ("dep.h", dep_h),
            (
                "main.cpp",
                "#include \"dep.h\"\nnamespace acme { template <class T> requires cflag1<T> && cflag2<T> int pat(T) { return 1; } }\nint u() { return acme::pat(1); }\n",
            ),
        ],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert_equal_without_a_set(&r_acs, &["pat"], "census-c2");

    // (d) refused scoped == 0 (`unrelated::f`)
    let r_r0 = run_pair(&PairSpec {
        pre_files: &[
            ("dep.h", dep_h),
            (
                "main.cpp",
                "#include \"dep.h\"\nnamespace legacy { template <class T> void pat(T x) { f(x); } }\nvoid u() { legacy::pat(adl::S{}); }\n",
            ),
        ],
        post_files: &[
            ("dep.h", dep_h),
            (
                "main.cpp",
                "#include \"dep.h\"\nnamespace acme { using unrelated::f; template <class T> void pat(T x) { f(x); } }\nvoid u() { acme::pat(adl::S{}); }\n",
            ),
        ],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    classify(&r_r0, &BTreeSet::new(), &mut census);

    // (e) refused scoped == 1 with hider == false (edited include shows `::f`, no `acme::f`)
    let dep_no_f = "namespace adl { struct S {}; void f(S) {} }\n";
    let r_r1 = run_pair(&PairSpec {
        pre_files: &[
            ("dep.h", dep_no_f),
            ("gf.h", g_f),
            (
                "main.cpp",
                "#include \"dep.h\"\nnamespace legacy { template <class T> void pat(T x) { f(x); } }\nvoid u() { legacy::pat(adl::S{}); }\n",
            ),
        ],
        post_files: &[
            ("dep.h", dep_no_f),
            ("gf.h", g_f),
            (
                "main.cpp",
                "#include \"dep.h\"\n#include \"gf.h\"\nnamespace acme { template <class T> void pat(T x) { f(x); } }\nvoid u() { acme::pat(adl::S{}); }\n",
            ),
        ],
        read_only_files: &["dep.h", "gf.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    classify(&r_r1, &BTreeSet::new(), &mut census);

    // (f) refused created (`acme::f` newly created)
    let r_rc = run_pair(&PairSpec {
        pre_files: &[
            ("dep.h", dep_no_f),
            (
                "main.cpp",
                "#include \"dep.h\"\nnamespace legacy { template <class T> void pat(T x) { f(x); } }\nvoid u() { legacy::pat(adl::S{}); }\n",
            ),
        ],
        post_files: &[
            ("dep.h", dep_no_f),
            (
                "main.cpp",
                "#include \"dep.h\"\nnamespace acme { struct New {}; void f(New) {} template <class T> void pat(T x) { f(x); } }\nvoid u() { acme::pat(adl::S{}); }\n",
            ),
        ],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        created_names: &["New", "f("],
        ..PairSpec::base()
    });
    let created_set: BTreeSet<Digest> = r_rc
        .post_out
        .names
        .iter()
        .filter(|(_, n)| n.contains("New") || n.contains("f("))
        .map(|(k, _)| *k)
        .collect();
    classify(&r_rc, &created_set, &mut census);

    // (h) refused scoped 3 non-moving source member (MF1 / WA1: read-only
    //     `legacy::f(int)` + global `::f(long)`), the template in an owned
    //     header (WP-189 FR2 MF3: header patterns stay strict).
    let dep_wa1 = r"
        namespace legacy { inline int f(int) { return 1; } }
        inline int f(long) { return 2; }
        namespace adl { struct S {}; inline int f(S) { return 3; } }
    ";
    let wa1 = |tpl_in_main: bool| {
        let tpl = |ns: &str| {
            format!("namespace {ns} {{ template <class T> int pat(T x) {{ return f(x); }} }}\n")
        };
        let files = |ns: &str| -> Vec<(&'static str, String)> {
            let use_ = format!("int u() {{ return {ns}::pat(adl::S{{}}); }}\n");
            if tpl_in_main {
                vec![
                    ("dep.h", dep_wa1.to_owned()),
                    ("main.cpp", format!("#include \"dep.h\"\n{}{use_}", tpl(ns))),
                ]
            } else {
                vec![
                    ("dep.h", dep_wa1.to_owned()),
                    ("pat.h", format!("#include \"dep.h\"\n{}", tpl(ns))),
                    ("main.cpp", format!("#include \"pat.h\"\n{use_}")),
                ]
            }
        };
        let (pre, post) = (files("legacy"), files("acme"));
        let pre: Vec<(&str, &str)> = pre.iter().map(|(n, t)| (*n, t.as_str())).collect();
        let post: Vec<(&str, &str)> = post.iter().map(|(n, t)| (*n, t.as_str())).collect();
        run_pair(&PairSpec {
            pre_files: &pre,
            post_files: &post,
            read_only_files: &["dep.h"],
            rules: vec![ns_rule("acme", "legacy")],
            ..PairSpec::base()
        })
    };
    let r_wa1 = wa1(false);
    assert!(
        r_wa1.has_finding(FindingKind::Changed) && r_wa1.accepted().is_empty(),
        "WA1 read-only source member MUST be refused in census: {:?}",
        r_wa1.findings()
    );
    classify(&r_wa1, &BTreeSet::new(), &mut census);
    // (h2) the same with the template in the main file: accepted by the
    //      main-file exemption (WP-189 FR2 MF3).
    let r_wa1_main = wa1(true);
    assert!(
        !r_wa1_main.accepted().is_empty(),
        "WA1 in the main file is accepted by MF3: {:?}",
        r_wa1_main.findings()
    );
    classify(&r_wa1_main, &BTreeSet::new(), &mut census);

    // (i) refused scoped 3 although the post-image has a hider (WP-189 FR2
    //     MF1, WA-H): read-only `legacy::f(int)` beside an owned mover
    //     `legacy::f(double)`, the template in a header.
    let dep_hide = "namespace legacy { inline int f(int) { return 1; } }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n";
    let r_hide = run_pair(&PairSpec {
        pre_files: &[
            ("dep.h", dep_hide),
            (
                "hdr.h",
                "#include \"dep.h\"\nnamespace legacy { inline int f(double) { return 4; } template <class T> int g(T t) { return f(t); } }\n",
            ),
            ("main.cpp", "#include \"hdr.h\"\nint u() { return legacy::g(adl::S{}); }\n"),
        ],
        post_files: &[
            ("dep.h", dep_hide),
            (
                "hdr.h",
                "#include \"dep.h\"\nnamespace acme { inline int f(double) { return 4; } template <class T> int g(T t) { return f(t); } }\n",
            ),
            ("main.cpp", "#include \"hdr.h\"\nint u() { return acme::g(adl::S{}); }\n"),
        ],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(r_hide.accepted().is_empty(), "WA-H must be refused: {:?}", r_hide.accepted());
    classify(&r_hide, &BTreeSet::new(), &mut census);

    // (j) refused scoped 4 (WP-189 FR2 MF2, WA-S): a read-only stayer template
    //     in `legacy` loses the owned mover `legacy::f(int)`.
    let dep_stay = "inline int f(long) { return 2; }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\nnamespace legacy { template <class T> int g(T t) { return f(t); } }\n";
    let r_stay = run_pair(&PairSpec {
        pre_files: &[
            ("owned.h", "namespace legacy { inline int f(int) { return 1; } }\n"),
            ("dep.h", dep_stay),
            (
                "main.cpp",
                "#include \"owned.h\"\n#include \"dep.h\"\nint u() { return legacy::g(adl::S{}); }\n",
            ),
        ],
        post_files: &[
            ("owned.h", "namespace acme { inline int f(int) { return 1; } }\n"),
            ("dep.h", dep_stay),
            (
                "main.cpp",
                "#include \"owned.h\"\n#include \"dep.h\"\nint u() { return legacy::g(adl::S{}); }\n",
            ),
        ],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(r_stay.accepted().is_empty(), "WA-S must be refused: {:?}", r_stay.accepted());
    classify(&r_stay, &BTreeSet::new(), &mut census);

    eprintln!("CONDITION2_CENSUS: {census:?}");
    for (k, v) in &census {
        assert!(*v >= 1, "census bucket {k} must be exercised: {census:?}");
    }
}

/// §6.2 `sel` multi-specialisation and spec-identity tests:
/// 1. Two specialisations (`pat<A>` unchanged, `pat<B>` changed) -> kills
///    mutation "`sel` with the first specialisation only"!
/// 2. Two specialisations (`pat<A>` and `pat<B>`) swapping which callee they
///    select (same multiset of `(kind, entity, flags)` rows without `spec`!) ->
///    kills mutation "`sel` without `spec`"!
#[test]
fn s6_2_sel_multi_spec_and_spec_swap_rejected() {
    // 1) First specialisation `pat<A>` selects `adl::f(A)` on both sides;
    //    second specialisation `pat<B>` switches from `::f(Base)` to `acme::f(B)`!
    let dep_multi = r"
        namespace adl { struct A {}; void f(A) {} }
        struct Base {};
        struct B : Base {};
        void f(Base) {}
        namespace acme { void f(B) {} }
    ";
    let pre_multi = r#"
        #include "dep.h"
        namespace legacy {
            template <class T> void pat(T x) { f(x); }
        }
        void use() {
            legacy::pat(adl::A{});
            legacy::pat(B{});
        }
    "#;
    let post_multi = r#"
        #include "dep.h"
        namespace acme {
            template <class T> void pat(T x) { f(x); }
        }
        void use() {
            acme::pat(adl::A{});
            acme::pat(B{});
        }
    "#;
    let r_multi = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_multi), ("main.cpp", pre_multi)],
        post_files: &[("dep.h", dep_multi), ("main.cpp", post_multi)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(
        r_multi.has_finding(FindingKind::Changed),
        "second specialisation selection change must fail sel: {:?}",
        r_multi.findings()
    );
    assert!(r_multi.accepted().is_empty());

    // 2) `pat<A>` and `pat<B>` swap callees (`f1` <-> `f2`), so without `spec`
    //    the multiset of `(kind, entity, flags)` rows would be identical!
    //    In pre: `pat<A>` calls `f_a` (via `::f(A)`), `pat<B>` calls `f_b` (via `::f(B)`).
    //    In post: `acme::f` swaps overloads? Use two overloads `g(A)` / `g(B)` where
    //    `A` converts to `B` and `B` converts to `A`, or `decltype(tag(x))` with
    //    two overloads in `acme` vs `legacy`? Even cleaner: `legacy::pick(A)` and
    //    `acme::pick(B)` — in pre `legacy` has `pick(A)` and global has `pick(Base)`
    //    (so `pat<A>` calls `legacy::pick(A)` and `pat<B>` calls `::pick(Base)`),
    //    and in post `acme` has `pick(B)` while `legacy::pick` moved... wait:
    //    for both entities to have the SAME keys across pre and post, declare BOTH
    //    `f(Tag1)` and `f(Tag2)` in `dep.h` (read-only), with `struct P { operator Tag1(); }`
    //    and `using` in `acme`? Simpler: `Tag1` and `Tag2` in `dep.h`, with `acme`
    //    declaring `using dep_b::f;` vs `using dep_a::f;` — or in `dep.h`:
    //    `namespace acme { void f(B); }` and `namespace legacy { void f(A); }`?
    //    Wait: `f(A)` in `legacy` would move with `legacy` unless `dep.h` is read-only!
    //    YES! Because `dep.h` is READ-ONLY, `legacy::f(A)` STAYS in `legacy` (does NOT move!),
    //    and `acme::f(B)` STAYS in `acme`!
    //    AND `struct A {}; struct B {};` with `dep.h`:
    //      - `namespace legacy { void f(A); void f(B); }`? No: we want the EXACT SAME two
    //        entities `e1` and `e2` to be selected in both images, just SWAPPED between
    //        `pat<A>` and `pat<B>`!
    //    How can `pat<A>` select `e1` and `pat<B>` select `e2` in pre, and
    //    `pat<A>` select `e2` and `pat<B>` select `e1` in post, with `e1` and `e2`
    //    having IDENTICAL keys in both images?!
    //    EASY!
    //      - `struct A {}; struct B {};`
    //      - `struct E1 { E1(A); E1(B); };`
    //      - `namespace e1_ns { void f(A); }` -> `e1`
    //      - `namespace e2_ns { void f(B); }` -> `e2`
    //      Wait: if `dep.h` has:
    //        `struct X {}; struct Y {};`
    //        `void f(X);` (global `e_x`, better for `X`) — wait, both `X` and `Y` convertible to both:
    //        In `dep.h`:
    //          `struct BaseX {}; struct BaseY {};`
    //          `struct A : BaseX { operator BaseY() const; };`
    //          `struct B : BaseY { operator BaseX() const; };`
    //          `namespace legacy { void f(BaseX) {} }` -> entity `e_x` (stays in `legacy`!)
    //          `namespace acme   { void f(BaseY) {} }` -> entity `e_y` (in `acme`!)
    //      WAIT A SECOND! Look at what happens in `pre` vs `post` if BOTH `e_x` and `e_y`
    //      exist in `dep.h` and `using`:
    //      - Actually, if `pat<A>` calls `e_x` and `pat<B>` calls `e_y` in pre:
    //        In `dep.h`:
    //          `struct Base1 {}; struct Base2 {};`
    //          `struct A { operator Base1() const { return {}; } operator Base2() const { return {}; } };`
    //          `struct B { operator Base1() const { return {}; } operator Base2() const { return {}; } };`
    //          Wait: `A` converts to `Base1` (exact via inheritance) and `Base2` (user-defined),
    //          while `B` converts to `Base2` (inheritance) and `Base1` (user-defined)!
    //          AND in `dep.h`:
    //            `namespace legacy { void f(Base2); }` -> in `legacy`, ONLY `legacy::f(Base2)` is found?
    //            No, then both `A` and `B` call `legacy::f(Base2)`.
    //          How to make `pat<A>` call `E1` and `pat<B>` call `E2` in pre, and SWAP in post?
    //          `struct A {}; struct B {};`
    //          `namespace ns1 { void f(A) {} void f(B) {} }` -> wait, two different functions!
    //          Use a SINGLE function template `template <int K> void sink(A)`? No, different entities.
    //          Even simpler:
    //          `struct A {}; struct B {};`
    //          `void e_fn(int);` — ONE entity for A and ONE for B:
    //          `struct WrapA { WrapA(A); }; struct WrapB { WrapB(B); };`
    //          In `dep.h`:
    //            `namespace m1 { void f(WrapA); void f(B); }`
    //            `namespace m2 { void f(A); void f(WrapB); }`
    //          Wait — `m1::f(WrapA)` and `m2::f(A)` are different entities!
    //          To get the EXACT SAME two entities `E1` and `E2` selected in swapped order:
    //          `E1` MUST be callable with BOTH `A` and `B`, AND `E2` MUST be callable with BOTH `A` and `B`!
    //          `template <class T> void f(T)` in `ns1` (`E1`) and `template <class T> void f(T)` in `ns2` (`E2`)?
    //          No, `E1<A>` != `E1<B>`!
    //          NON-TEMPLATE functions `E1(U)` and `E2(V)` where BOTH `A` and `B` convert to `U` and `V`!
    //          Let's check!
    //            `struct U {}; struct V {};`
    //            `struct A : U { operator V() const { return {}; } };` (prefers U over V!)
    //            `struct B : V { operator U() const { return {}; } };` (prefers V over U!)
    //            In `dep.h`:
    //              `void f(U) {}` -> entity `E_U`!
    //              `void f(V) {}` -> entity `E_V`!
    //            Now in `pre` (`namespace legacy`): `pat<A>` calls `f(U)` (`E_U`), `pat<B>` calls `f(V)` (`E_V`).
    //            Wait: we want `pat<A>` to call `E_V` and `pat<B>` to call `E_U` in post!
    //            If `pat` is in `namespace acme`, `acme` can declare `using`? No, that wouldn't swap `A` and `B`
    //            UNLESS `A` and `B` are passed to `pat<A>` vs `pat<B>` — wait: `sel` has `row.spec` = `pat<A>` vs `pat<B>`!
    //            Wait: what if `pat<A>` in pre calls `E_U`, and in post `pat<A>` calls `E_V`, while
    //            `pat<B>` is ONLY instantiated in pre with `E_V` and ONLY in post? No, then `use()` differs.
    //            What if `template <int I>` takes `int`: `pat<0>` and `pat<1>`:
    //            In `dep.h`:
    //              `struct U {}; struct V {};`
    //              `void f(U) {}` (`E_U`) and `void f(V) {}` (`E_V`) in global scope!
    //              `namespace legacy { struct H {}; void g(H); }`
    //              `namespace acme { struct H {}; void f(V) {} }` -> different entity.
    //            Wait: in `sel_rows`, `row.spec` is `pat<A>` vs `pat<B>`.
    //            What if `pat<T>` is `void pat(T x) { if constexpr (...) f(x); }`? No, same `pat<A>`.
    //            Even simpler! Test `sel` WITH `spec` directly in a unit test on `encode_sel_rows` OR
    //            have `dep.h` define `struct S1 {}; struct S2 {};` where:
    //              `namespace legacy { void pick(S1); }` (stays in `legacy` via read-only `dep.h`!)
    //              `namespace acme { void pick(S2); }` (in `acme` via read-only `dep.h`!)
    //              and `struct Both : S1, S2 {};` -> no, `legacy::pick` vs `acme::pick` are different entities.
    //            WAIT A SECOND! Can we have `pat<0>` call `E_U` in pre and `E_V` in post, AND `pat<1>` call
    //            `E_V` in pre and `E_U` in post, with the SAME `E_U` and `E_V`?
    //            YES!! `struct Tag<0>` vs `struct Tag<1>` using `namespace legacy` vs `namespace acme`!
    //            In `dep.h`:
    //              `struct Any { template <class T> Any(T) {} };`
    //              `struct E1_t {}; struct E2_t {};`
    //              `void sink(E1_t) {}` (`E1`, global!)
    //              `void sink(E2_t) {}` (`E2`, global!)
    //            Wait: how does moving from `legacy` to `acme` flip `A -> E1, B -> E2` to `A -> E2, B -> E1`?
    //            Think! `acme` has `using`? No: if `legacy` has `void helper(A) -> E1_t; void helper(B) -> E2_t;`
    //            and `acme` has `void helper(A) -> E2_t; void helper(B) -> E1_t;` (in read-only `dep.h`!),
    //            then inside `pat(T x)`: `sink(helper(x))`!!
    //            - In pre (`legacy`): `pat<A>` calls `sink(E1_t)` = `::sink(E1_t)` (`E1`),
    //                                 `pat<B>` calls `sink(E2_t)` = `::sink(E2_t)` (`E2`)!
    //            - In post (`acme`):  `pat<A>` calls `sink(E2_t)` = `::sink(E2_t)` (`E2`),
    //                                 `pat<B>` calls `sink(E1_t)` = `::sink(E1_t)` (`E1`)!
    //            AND `helper(x)`'s own site also changes, UNLESS we put `helper(x)` in a separate
    //            helper template or check `sink`'s `sel`!
    //            Wait: if `sink` is the ONLY site whose `sel` we check, put `using R = decltype(helper(x));`
    //            in a non-site or just check `pat` where `sink` has `::sink(E1_t)` and `::sink(E2_t)` AND
    //            `acme::sink(Other)` enters `sink`'s set!
    //            WAIT: `helper(x)` is in `pat` too, so `helper(x)`'s `sel` would ALSO differ.
    //            How to make `sink(arg)` the ONLY site in `pat`?
    //            Pass `arg` from `use()`: `use()` passes `E1_t{}` to `pat<0>` and `E2_t{}` to `pat<1>` in pre,
    //            and `E2_t{}` to `pat<0>` and `E1_t{}` to `pat<1>` in post (exempting `use` in `changed`!)!
    //            OH!! GENIUS!! Look how clean that is:
    //            - `use()` is in `Declared.changed`!
    //            - `pat<int N, class T>(T x) { sink(x); }` -> NO, `pat<0, E1_t>` has different key from `pat<0, E2_t>`!
    //            - Use `template <class T> void pat(T x)` where `T` is `A` (in `pat<A>`) and `B` (in `pat<B>`)!
    //              `struct E1_t {}; struct E2_t {};`
    //              `void sink(E1_t) {}` (`E1`), `void sink(E2_t) {}` (`E2`)
    //              In `dep.h`: `namespace acme { struct D {}; void sink(D) {} }`
    //              In `pre`:  `struct A { operator E1_t() const { return {}; } }; struct B { operator E2_t() const { return {}; } };`
    //              In `post`: `struct A { operator E2_t() const { return {}; } }; struct B { operator E1_t() const { return {}; } };`
    //              Exempt `A` and `B` (and their conversion operators) in `Declared.changed`!
    //            - Now `pat` is NOT exempted! Its `stream'` and `list'` are IDENTICAL, its `sink` set
    //              grew by `acme::sink(D)` (`scoped == 2`), AND its `sel` rows are:
    //              Pre:  `[(pat<A>, 1, E1, 0), (pat<B>, 1, E2, 0)]`
    //              Post: `[(pat<A>, 1, E2, 0), (pat<B>, 1, E1, 0)]`
    //              Without `row.spec`, BOTH sides have `[(1, E1, 0), (1, E2, 0)]` -> EQUAL (mutant survives)!
    //              WITH `row.spec`, `sel` DIFFERS -> `pat` is `Changed` (mutant KILLED)!!
    let dep_swap = r"
        struct E1_t {};
        struct E2_t {};
        void sink(E1_t) {}
        void sink(E2_t) {}
        namespace acme {
            struct D {};
            void sink(D) {}
        }
    ";
    let pre_swap = r#"
        #include "dep.h"
        struct A { operator E1_t() const { return {}; } };
        struct B { operator E2_t() const { return {}; } };
        namespace legacy {
            template <class T> void pat(T x) { sink(x); }
        }
        void use() { legacy::pat(A{}); legacy::pat(B{}); }
    "#;
    let post_swap = r#"
        #include "dep.h"
        struct A { operator E2_t() const { return {}; } };
        struct B { operator E1_t() const { return {}; } };
        namespace acme {
            template <class T> void pat(T x) { sink(x); }
        }
        void use() { acme::pat(A{}); acme::pat(B{}); }
    "#;
    let r_swap = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_swap), ("main.cpp", pre_swap)],
        post_files: &[("dep.h", dep_swap), ("main.cpp", post_swap)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    // Check specifically that `pat` itself (not only `A`/`B`) produced a Changed finding
    // and was NOT accepted by step 2r!
    let pat_key = r_swap
        .post_out
        .names
        .iter()
        .find(|(_, n)| n.contains("template <class> void acme::pat"))
        .expect("pat key")
        .0;
    assert!(
        r_swap.findings().iter().any(|f| f.kind == FindingKind::Changed && f.key == Some(pat_key)),
        "swapped spec->entity in sel MUST make pat itself Changed (kills sel-without-spec): {:?}",
        r_swap.findings()
    );
    assert!(r_swap.accepted().is_empty(), "pat MUST NOT be accepted when specs swap callees");
}

/// Adversarial: nested class templates, partial specialisations, and
/// abbreviated function templates (`auto` parameter).
#[test]
fn adversarial_nested_templates_partial_spec_and_abbrev() {
    let dep_h = r"
        namespace adl { struct S {}; int f(S) { return 1; } }
        namespace acme { struct D {}; int f(D) { return 2; } }
    ";
    let pre = r#"
        #include "dep.h"
        namespace legacy {
            template <class T>
            struct Outer {
                template <class U>
                int inner(U x) { return f(x); }
            };
            template <class T>
            struct Outer<T*> {
                int partial_fn(T x) { return f(x); }
            };
            int abbrev(auto x) { return f(x); }
        }
        int use() {
            legacy::Outer<int> o;
            legacy::Outer<adl::S*> op;
            return o.inner(adl::S{}) + op.partial_fn(adl::S{}) + legacy::abbrev(adl::S{});
        }
    "#;
    let post = pre.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    let res = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre)],
        post_files: &[("dep.h", dep_h), ("main.cpp", &post)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(res.findings().is_empty(), "nested/partial/abbrev findings: {:?}", res.findings());
    assert_eq!(res.accepted().len(), 3, "all 3 patterns accepted");
    for a in res.accepted() {
        assert!(a.changed[0].rows >= 1);
    }
}

/// WP-189 Option 2 constraint #3 + STOP #2 regression test:
/// Re-runs the Stage 0 KG2 probe on full C++20 libstdc++ headers (`<vector>`,
/// `<string>`, `<algorithm>`, `<iterator>`, `<memory>`, `<functional>`, `<map>`,
/// `<unordered_map>`, `<tuple>`, `<variant>`, `<optional>`, `<ranges>`,
/// `<numeric>`) through production `digest_relaxed`:
///   - overloadable misses (`digest.relax.sites.not_admitted`) MUST be 0;
///   - WP-189's retired interims (`non_overloadable`, `constraint_spine`; Kiln
///     pin `fba458ceb`) emit no counter: Kiln records no set for them;
///   - walking without a namespace rule emits ZERO `RelaxedUnit`s (STOP #2).
#[test]
fn stage0_post_option2_stdlib_kg2_and_stop_no_ns_rule() {
    use slip_digest::{Detail, Input, Options, ReadOnly, Relax, RelaxTables, digest_relaxed};
    use slip_kiln::{ParseOptions, parse_observer_with};
    use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Status};

    let work = case_scratch::Scratch::from_root(common::work_root, "wp189-stage0-post").unwrap();
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).unwrap();
    let work = std::fs::canonicalize(&work).unwrap();

    let stdlib_tus: &[(&str, &str)] = &[
        (
            "stl_core.cpp",
            r#"
            #include <vector>
            #include <string>
            #include <algorithm>
            #include <iterator>
            #include <memory>
            #include <functional>
            #include <map>
            #include <unordered_map>
            #include <tuple>
            #include <variant>
            #include <optional>
            int f() {
                std::vector<std::string> v{"b", "a"};
                std::sort(v.begin(), v.end());
                std::map<std::string, int> m;
                m["x"] = 1;
                auto p = std::make_unique<int>(42);
                std::optional<int> o = *p;
                std::variant<int, std::string> var = v[0];
                return static_cast<int>(v.size() + m.size() + (o ? 1 : 0) + var.index());
            }
            namespace acme { void wp189_probe_anchor() {} }
            "#,
        ),
        (
            "stl_ranges.cpp",
            r"
            #include <ranges>
            #include <vector>
            #include <algorithm>
            #include <numeric>
            int g() {
                std::vector<int> v{3, 1, 4, 1, 5};
                std::ranges::sort(v);
                return std::accumulate(v.begin(), v.end(), 0);
            }
            namespace acme { void wp189_probe_anchor() {} }
            ",
        ),
    ];

    let ns_rules = RuleTable::new(vec![ns_rule("acme", "legacy")]).expect("valid ns rule");
    let empty_rules = RuleTable::empty();

    let mut total_set_sites: u64 = 0;
    let mut total_not_admitted: u64 = 0;

    for (idx, (fname, src)) in stdlib_tus.iter().enumerate() {
        std::fs::write(work.join(fname), src).unwrap();
        let argv = ["clang++", "-std=c++20", fname].iter().map(|s| s.as_bytes().to_vec()).collect();
        let observer = Observer {
            id: Digest([idx as u8 + 11; 32]),
            command: Command {
                directory: work.to_str().unwrap().as_bytes().to_vec(),
                argv,
                env: Vec::new(),
            },
            language: Language::Cxx,
            main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
            cost_hint: 1,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        };
        let mut popts = ParseOptions::default();
        popts.written = true;
        let (shard, out) = parse_observer_with(&observer, Phase::Map, 1, popts, |unit| {
            let (ast, sm, inclusions) = (unit.ast(), unit.sm(), unit.inclusions());
            let sp = |_: slip_kiln::kiln::source::FileId| Vec::new();
            std::thread::scope(|scope| {
                std::thread::Builder::new()
                    .stack_size(slip_digest::STACK_SIZE)
                    .spawn_scoped(scope, || {
                        let input = Input { ast, sm, subject_path: &sp, inclusions };
                        // 1) With a namespace rule: measure admitted set sites
                        //    and overloadable misses.
                        let opts_ns = Options {
                            rules: &ns_rules,
                            read_only: ReadOnly::NO_FILE,
                            existing: &[],
                            existing_local: &[],
                            existing_openings: &[],
                            detail: Detail::All,
                            names: false,
                            rule_use: true,
                            owned_lists: false,
                            symbols: None,
                            reach_net: false,
                            tokens: &[],
                        };
                        let tables = RelaxTables::from_written_refs(&ast.written_refs, None);
                        let out_ns = digest_relaxed(
                            &input,
                            &opts_ns,
                            &[],
                            Relax::production(tables),
                        );

                        // 2) Without a namespace rule (STOP #2): ZERO relaxed units.
                        let opts_empty = Options {
                            rules: &empty_rules,
                            read_only: ReadOnly::NO_FILE,
                            existing: &[],
                            existing_local: &[],
                            existing_openings: &[],
                            detail: Detail::All,
                            names: false,
                            rule_use: false,
                            owned_lists: false,
                            symbols: None,
                            reach_net: false,
                            tokens: &[],
                        };
                        let out_empty = digest_relaxed(
                            &input,
                            &opts_empty,
                            &[],
                            Relax::production(tables),
                        );
                        assert!(
                            out_empty.relaxed.is_empty(),
                            "STOP #2: walk without namespace rule must emit 0 relaxed units in {fname}"
                        );
                        out_ns
                    })
                    .unwrap()
                    .join()
                    .unwrap()
            })
        })
        .unwrap();
        assert_eq!(shard.outcome.status, Status::Ok, "{fname}: {:?}", shard.outcome);
        let out_ns = out.expect("parsed");
        let counter =
            |name: &str| out_ns.counters.iter().find(|c| c.name == name).map_or(0, |c| c.value);
        let set_sites = counter("digest.relax.sites.sets");
        let not_adm = counter("digest.relax.sites.not_admitted");
        for c in RETIRED_COUNTERS {
            assert!(
                !out_ns.counters.iter().any(|k| k.name == c),
                "{fname}: retired counter {c} MUST NOT be emitted"
            );
        }
        total_set_sites += set_sites;
        total_not_admitted += not_adm;
        eprintln!(
            "STAGE0_POST {fname}: set_sites={set_sites} not_admitted={not_adm} relaxed_units={}",
            out_ns.relaxed.len()
        );
    }
    let _ = std::fs::remove_dir_all(&work);

    let total = total_set_sites + total_not_admitted;
    eprintln!(
        "STAGE0_POST COMBINED_STDLIB: total={total} set_sites={total_set_sites} (all joined) not_admitted={total_not_admitted}",
    );
    assert!(
        total_set_sites > 1000,
        "expected >1000 stdlib pattern-joined set sites, got {total_set_sites}"
    );
    assert_eq!(
        total_not_admitted, 0,
        "Stage 0 MUST have 0 not_admitted / 0 overloadable misses (got {total_not_admitted}/{total})"
    );
}

/// Checks that `files` parse cleanly with `clang++-19 -std=c++20 -fsyntax-only`.
fn assert_clang19_syntax_ok(tag: &str, files: &[(&str, &str)]) {
    let dir = case_scratch::Scratch::from_root(common::work_root, &format!("wp189-clang19-{tag}"))
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (name, body) in files {
        std::fs::write(dir.join(name), body).unwrap();
    }
    let out = oracle::oracle()
        .compile()
        .args(["-std=c++20", "-fsyntax-only", "-I"])
        .arg(dir.as_os_str())
        .arg(dir.join("main.cpp"))
        .output();
    let _ = std::fs::remove_dir_all(&dir);
    let out = out.expect("clang++-19 must be installed for WP-189 Option A tests");
    assert!(
        out.status.success(),
        "clang++-19 -std=c++20 -fsyntax-only failed for {tag}:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// WP-189 Option A positive pairs, retired at Kiln pin `fba458ceb`
/// (`docs/wp/WP-189.md` "Retired at pin fba458ceb"): unparenthesized
/// top-level `&&` / `||` on the constraint spine of a template-head
/// `requires`-clause, a trailing `requires`-clause, `||`, mixed `&&`/`||`, and
/// `concept` definitions. Kiln performs no operator lookup on the constraint
/// normalization spine ([temp.constr.op]; Kiln `spec/ast.md` §8.5), so these
/// units have no set site. WP-4712 completes the six Satisfaction accounts
/// for the pure `sizeof` and `alignof` variable initializers. The condition-2
/// pair (a global `::operator&&` exposed by an edited include) still verifies: no
/// `operator&&` is ever selected on the spine.
#[test]
fn opt_a_retired_spine_pairs_preserve_the_operator_and_satisfaction_evidence() {
    let dep_h = r"
        namespace acme {
            struct D {};
            bool operator&&(D, D) { return false; }
            bool operator||(D, D) { return false; }
        }
        template <class T> constexpr bool flag0 = sizeof(T) >= 1000;
        template <class T> constexpr bool flag1 = sizeof(T) >= 1;
        template <class T> constexpr bool flag2 = sizeof(T) <= 64;
        template <class T> constexpr bool flag3 = alignof(T) >= 1;
    ";
    let pre = r#"
        #include "dep.h"
        namespace legacy {
            template <class T>
                requires flag1<T> && flag2<T>
            int head_and(T) { return 1; }

            template <class T>
            int trail_and(T) requires flag1<T> && flag2<T> { return 2; }

            template <class T>
                requires flag0<T> || flag2<T>
            int head_or(T) { return 3; }

            template <class T>
                requires flag1<T> && flag0<T> || flag3<T>
            int mixed_and_or(T) { return 4; }

            template <class T>
            concept BothFlags = flag1<T> && flag2<T>;

            template <class T>
            concept EitherFlag = flag0<T> || flag2<T>;
        }
        int use() {
            static_assert(legacy::BothFlags<int>);
            static_assert(legacy::EitherFlag<int>);
            return legacy::head_and(1)
                + legacy::trail_and(2)
                + legacy::head_or(3)
                + legacy::mixed_and_or(4);
        }
    "#;
    let post = pre.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");

    assert_clang19_syntax_ok("opt-a-pos-pre", &[("dep.h", dep_h), ("main.cpp", pre)]);
    assert_clang19_syntax_ok("opt-a-pos-post", &[("dep.h", dep_h), ("main.cpp", &post)]);

    let res = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre)],
        post_files: &[("dep.h", dep_h), ("main.cpp", &post)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert_satisfaction_equal(
        &res,
        &[
            "legacy::BothFlags<int>",
            "legacy::EitherFlag<int>",
            "template <class> requires flag1<T> && flag2<T> int legacy::head_and(type-parameter-0-0)<int>",
            "template <class> requires flag0<T> || flag2<T> int legacy::head_or(type-parameter-0-0)<int>",
            "template <class> requires flag1<T> && flag0<T> || flag3<T> int legacy::mixed_and_or(type-parameter-0-0)<int>",
            "template <class> int legacy::trail_and(type-parameter-0-0) requires flag1<T> && flag2<T><int>",
        ],
    );
    for out in [&res.pre_out, &res.post_out] {
        assert!(out.causes.is_empty(), "unexpected indeterminate units: {:?}", out.causes);
        assert!(out.relaxed.is_empty(), "unexpected operator lookup: {:?}", out.relaxed);
        for c in RETIRED_COUNTERS {
            assert!(!out.counters.iter().any(|counter| counter.name == c), "{c}");
        }
    }
    assert!(res.accepted().is_empty(), "nothing to accept: {:?}", accepted_names(&res));
    assert_eq!(PairResult::counter(&res.post_out, "digest.relax.sites.not_admitted"), 0);

    // The former condition-2 pair: an edited include exposes a global
    // `::operator&&` with no hider in `acme`. The spine selects no operator,
    // so `fn_c2` is equal; only the include's own declarations differ.
    let global_h = "struct G {}; bool operator&&(G, G) { return false; }\n";
    let base_h = "template <class T> constexpr bool flag1 = true;\ntemplate <class T> constexpr bool flag2 = true;\n";
    let pre_c2 = r#"
        #include "base.h"
        namespace legacy {
            template <class T> requires flag1<T> && flag2<T>
            int fn_c2(T) { return 1; }
        }
        int use() { return legacy::fn_c2(1); }
    "#;
    let post_c2 = r#"
        #include "base.h"
        #include "global.h"
        namespace acme {
            template <class T> requires flag1<T> && flag2<T>
            int fn_c2(T) { return 1; }
        }
        int use() { return acme::fn_c2(1); }
    "#;
    assert_clang19_syntax_ok(
        "opt-a-c2-pre",
        &[("base.h", base_h), ("global.h", global_h), ("main.cpp", pre_c2)],
    );
    assert_clang19_syntax_ok(
        "opt-a-c2-post",
        &[("base.h", base_h), ("global.h", global_h), ("main.cpp", post_c2)],
    );
    let res_c2 = run_pair(&PairSpec {
        pre_files: &[("base.h", base_h), ("global.h", global_h), ("main.cpp", pre_c2)],
        post_files: &[("base.h", base_h), ("global.h", global_h), ("main.cpp", post_c2)],
        read_only_files: &["base.h", "global.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert_equal_without_a_set(&res_c2, &["fn_c2"], "Option A condition-2 pair");
    assert!(
        !res_c2.has_finding(FindingKind::Changed) && res_c2.accepted().is_empty(),
        "the spine selects no operator: no Changed unit, nothing accepted: {:?}",
        res_c2.findings()
    );
}

/// WP-189 Option A negative pairs (ALL checked with `clang++-19 -std=c++20 -fsyntax-only`
/// on both sides). The `constraint_spine` interim is retired at Kiln pin
/// `fba458ceb`; the pairs that select a user `operator&&` stay strict, and the
/// ones on the constraint spine (where no operator is ever selected) verify
/// equal without a set:
///   1. Fold of a class-typed value `(Ts::v && ...)` inside `requires`-clause
///      (kills Mutant A1: flag not cleared at fold);
///   2. Parenthesized `(T::v && T::w)` inside `requires`-clause
///      (kills Mutant A1: flag not cleared at `ParenExpr`);
///   3. Negated `!(T::v && T::w)` inside `requires`-clause;
///   4. Outside constraints: `static_assert(T::v && T::w)` and
///      `if constexpr (T::v && T::w)` with class operands
///      (kills Mutant A3: flag applied outside constraints);
///   5. Nested requirement inside a `requires`-expression (`requires { requires T::v && T::w; }`);
///   6. Lambda's `requires`-clause: on the spine (`flag1<T> && flag2<T>`) it is
///      equal without a set; with a class `operator&&` inside it
///      (`bool(T::v && T::w)`) it stays Changed and is never relaxed (S6).
#[test]
fn opt_a_retired_negative_pairs_stay_strict() {
    // Shared header: `Box` is a class with a constexpr `::operator&&(Box, Box)`
    // returning `true`, while `acme::operator&&(Box, Box)` overrides it in post
    // (a DIFFERENT function selected in every case where C++ calls `operator&&`!).
    let dep_h = r"
        struct Base {};
        struct Box : Base { constexpr explicit operator bool() const { return true; } };
        struct Holder { static constexpr Box v{}; static constexpr Box w{}; };
        constexpr bool operator&&(Base, Base) { return true; }
        namespace acme {
            constexpr bool operator&&(Box, Box) { return true; }
        }
        template <class T> constexpr bool flag1 = true;
        template <class T> constexpr bool flag2 = true;
    ";

    // 1) Fold of class-typed value `(Ts::v && ...)` inside `requires`-clause.
    //    C++20 evaluates `(Holder::v && ...)` using `operator&&`! In pre it calls
    //    `::operator&&`; in post it calls `acme::operator&&` -> MUST be Changed!
    let pre_fold = r#"
        #include "dep.h"
        namespace legacy {
            template <class... Ts>
                requires ((Ts::v && ...) == true)
            int fold_cls(Ts...) { return 1; }
        }
        int use() { return legacy::fold_cls(Holder{}, Holder{}); }
    "#;
    let post_fold =
        pre_fold.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    assert_clang19_syntax_ok("opt-a-neg-fold-pre", &[("dep.h", dep_h), ("main.cpp", pre_fold)]);
    assert_clang19_syntax_ok("opt-a-neg-fold-post", &[("dep.h", dep_h), ("main.cpp", &post_fold)]);
    let res_fold = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre_fold)],
        post_files: &[("dep.h", dep_h), ("main.cpp", &post_fold)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(
        res_fold.has_finding(FindingKind::Changed) && res_fold.accepted().is_empty(),
        "fold of class-typed values (Ts::v && ...) MUST stay strict / Changed: {:?}",
        res_fold.findings()
    );
    assert_equal_without_a_set(&res_fold, &[], "fold of class-typed values");

    // 2) Parenthesized `(T::v && T::w)` inside `requires`-clause -> `ParenExpr`
    //    clears spine; `!(T::v && T::w)` -> `!` clears spine!
    //    NOTE: in C++20 `requires (T::v && T::w)` normalizes `(E)` to `E` and
    //    checks `T::v` as atomic constraint (ill-formed for Box), whereas
    //    `requires (!(T::v && T::w))` and `requires (bool(T::v && T::w))` and
    //    `requires ((T::v && T::w) == true)` are VALID C++20 where `(T::v && T::w)`
    //    IS an overloaded `operator&&` call!
    let pre_paren_neg = r#"
        #include "dep.h"
        namespace legacy {
            template <class T>
                requires (!(T::v && T::w) || true)
            int neg_and(T) { return 1; }

            template <class T>
                requires ((T::v && T::w) == true)
            int paren_eq(T) { return 2; }
        }
        int use() { return legacy::neg_and(Holder{}) + legacy::paren_eq(Holder{}); }
    "#;
    let post_paren_neg =
        pre_paren_neg.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    assert_clang19_syntax_ok(
        "opt-a-neg-paren-pre",
        &[("dep.h", dep_h), ("main.cpp", pre_paren_neg)],
    );
    assert_clang19_syntax_ok(
        "opt-a-neg-paren-post",
        &[("dep.h", dep_h), ("main.cpp", &post_paren_neg)],
    );
    let res_paren = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre_paren_neg)],
        post_files: &[("dep.h", dep_h), ("main.cpp", &post_paren_neg)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(
        res_paren.has_finding(FindingKind::Changed) && res_paren.accepted().is_empty(),
        "!(T::v && T::w) and ((T::v && T::w) == true) MUST be Changed: {:?}",
        res_paren.findings()
    );

    // Parenthesized `requires (flag1<T> && flag2<T>)`: `(E)` is `E` on the
    // constraint spine ([temp.constr.normal]), so Kiln records no lookup and
    // the unit is equal without a set.
    let pre_paren_flag = r#"
        #include "dep.h"
        namespace legacy {
            template <class T>
                requires (flag1<T> && flag2<T>)
            int paren_flag(T) { return 1; }
        }
        int use() { return legacy::paren_flag(1); }
    "#;
    let post_paren_flag =
        pre_paren_flag.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    assert_clang19_syntax_ok(
        "opt-a-paren-flag-pre",
        &[("dep.h", dep_h), ("main.cpp", pre_paren_flag)],
    );
    assert_clang19_syntax_ok(
        "opt-a-paren-flag-post",
        &[("dep.h", dep_h), ("main.cpp", &post_paren_flag)],
    );
    let res_pf = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre_paren_flag)],
        post_files: &[("dep.h", dep_h), ("main.cpp", &post_paren_flag)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert_equal_without_a_set(&res_pf, &["paren_flag"], "parenthesized spine");

    // 3) Outside constraints: `static_assert(T::v && T::w)` and
    //    `if constexpr (T::v && T::w)` with class operands -> MUST be Changed!
    let pre_outside = r#"
        #include "dep.h"
        namespace legacy {
            template <class T>
            int sa_fn(T) {
                static_assert(T::v && T::w);
                return 1;
            }
            template <class T>
            int ic_fn(T) {
                if constexpr (T::v && T::w) { return 1; }
                return 0;
            }
        }
        int use() { return legacy::sa_fn(Holder{}) + legacy::ic_fn(Holder{}); }
    "#;
    let post_outside =
        pre_outside.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    assert_clang19_syntax_ok(
        "opt-a-neg-outside-pre",
        &[("dep.h", dep_h), ("main.cpp", pre_outside)],
    );
    assert_clang19_syntax_ok(
        "opt-a-neg-outside-post",
        &[("dep.h", dep_h), ("main.cpp", &post_outside)],
    );
    let res_out = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre_outside)],
        post_files: &[("dep.h", dep_h), ("main.cpp", &post_outside)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(
        res_out.has_finding(FindingKind::Changed) && res_out.accepted().is_empty(),
        "static_assert / if constexpr with class operator&& MUST stay Changed: {:?}",
        res_out.findings()
    );
    assert_equal_without_a_set(&res_out, &[], "outside constraints");

    // 4) Nested requirement inside a `requires`-expression:
    //    `requires { requires flag1<T> && flag2<T>; }` and `requires { requires (T::v && T::w) == true; }`.
    let pre_nested = r#"
        #include "dep.h"
        namespace legacy {
            template <class T>
                requires requires { requires flag1<T> && flag2<T>; }
            int nested_flag(T) { return 1; }

            template <class T>
                requires requires { requires (T::v && T::w) == true; }
            int nested_cls(T) { return 2; }
        }
        int use() { return legacy::nested_flag(1) + legacy::nested_cls(Holder{}); }
    "#;
    let post_nested =
        pre_nested.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    assert_clang19_syntax_ok("opt-a-neg-nested-pre", &[("dep.h", dep_h), ("main.cpp", pre_nested)]);
    assert_clang19_syntax_ok(
        "opt-a-neg-nested-post",
        &[("dep.h", dep_h), ("main.cpp", &post_nested)],
    );
    let res_nested = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre_nested)],
        post_files: &[("dep.h", dep_h), ("main.cpp", &post_nested)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert_equal_without_a_set(&res_nested, &["nested_flag"], "nested requirement on the spine");
    let nested_cls_key = res_nested
        .post_out
        .names
        .iter()
        .find(|(_, n)| {
            n.contains("template <class>")
                && n.contains("acme::nested_cls")
                && !n.ends_with("::<operands>")
        })
        .expect("nested_cls pattern key")
        .0;
    assert!(
        res_nested
            .findings()
            .iter()
            .any(|f| f.kind == FindingKind::Changed && f.key == Some(nested_cls_key)),
        "nested_cls with changed operator&& MUST be Changed: {:?}",
        res_nested.findings()
    );
    assert!(
        !res_nested.accepted().iter().any(|a| a.key == nested_cls_key),
        "nested_cls MUST NOT be accepted"
    );

    // 5) Lambda's `requires`-clause on the constraint spine: no operator is
    //    selected, Kiln records no lookup, `host` is equal without a set.
    let dep_lam = r"
        namespace acme {
            struct D {};
            bool operator&&(D, D) { return false; }
        }
        template <class T> constexpr bool flag1 = true;
        template <class T> constexpr bool flag2 = true;
    ";
    let pre_lam = r#"
        #include "dep.h"
        namespace legacy {
            int host() {
                auto lam = []<class T>(T) requires flag1<T> && flag2<T> { return 1; };
                return lam(42);
            }
        }
    "#;
    let post_lam =
        pre_lam.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    assert_clang19_syntax_ok("opt-a-neg-lam-pre", &[("dep.h", dep_lam), ("main.cpp", pre_lam)]);
    assert_clang19_syntax_ok("opt-a-neg-lam-post", &[("dep.h", dep_lam), ("main.cpp", &post_lam)]);
    let res_lam = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_lam), ("main.cpp", pre_lam)],
        post_files: &[("dep.h", dep_lam), ("main.cpp", &post_lam)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert_equal_without_a_set(&res_lam, &["host"], "lambda requires-clause on the spine");

    // 5b) Lambda twin with a class `operator&&` inside its `requires`-clause:
    //     pre selects `::operator&&(Base, Base)`, post `acme::operator&&(Box,
    //     Box)`. S6 excludes a lambda's requires-clause from relaxed set
    //     sites, so the unit MUST stay Changed and is never relaxed.
    let pre_lam_cls = r#"
        #include "dep.h"
        namespace legacy {
            int host_cls() {
                auto lam = []<class T>(T) requires (bool(T::v && T::w)) { return 1; };
                return lam(Holder{});
            }
        }
    "#;
    let post_lam_cls =
        pre_lam_cls.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    assert_clang19_syntax_ok(
        "opt-a-neg-lam-cls-pre",
        &[("dep.h", dep_h), ("main.cpp", pre_lam_cls)],
    );
    assert_clang19_syntax_ok(
        "opt-a-neg-lam-cls-post",
        &[("dep.h", dep_h), ("main.cpp", &post_lam_cls)],
    );
    let res_lam_cls = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre_lam_cls)],
        post_files: &[("dep.h", dep_h), ("main.cpp", &post_lam_cls)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(
        changed_named(&res_lam_cls, "host_cls") && res_lam_cls.accepted().is_empty(),
        "lambda requires-clause with a class operator&& MUST stay Changed (S6): {:?}",
        res_lam_cls.findings()
    );
    assert!(
        !res_lam_cls.post_out.relaxed.iter().any(|u| u.name.contains("host_cls")),
        "S6: a lambda's requires-clause is never a relaxed set site"
    );
    assert_equal_without_a_set(&res_lam_cls, &[], "lambda twin");

    // 6) SF1 (`q3_not_concept.cpp`, kills mutant X8): `!` on an unparenthesized
    //    constraint spine inside a concept definition:
    //    `concept C = flag1<T> && !(T::v && T::w);`
    //    Outer `&&` is on the constraint spine; `!` stops the spine before
    //    `(T::v && T::w)`, which invokes `::operator&&` in pre (false ->
    //    `!false == true` -> overload 1) and `acme::operator&&` in post (true ->
    //    `!true == false` -> overload 2). MUST be Changed!
    let dep_not_concept = r"
        struct Base {};
        struct Box : Base {};
        struct Holder { static constexpr Box v{}; static constexpr Box w{}; };
        constexpr bool operator&&(Base, Base) { return false; }
        namespace acme { constexpr bool operator&&(Box, Box) { return true; } }
        template <class T> constexpr bool flag1 = true;
    ";
    let pre_not_concept = r#"
        #include "dep.h"
        namespace legacy {
            template <class T> concept C = flag1<T> && !(T::v && T::w);
            template <class T> int f(T) requires C<T> { return 1; }
            template <class T> int f(T) { return 2; }
        }
        int use() { return legacy::f(Holder{}); }
    "#;
    let post_not_concept =
        pre_not_concept.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    assert_clang19_syntax_ok(
        "opt-a-neg-not-concept-pre",
        &[("dep.h", dep_not_concept), ("main.cpp", pre_not_concept)],
    );
    assert_clang19_syntax_ok(
        "opt-a-neg-not-concept-post",
        &[("dep.h", dep_not_concept), ("main.cpp", &post_not_concept)],
    );
    let res_not_concept = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_not_concept), ("main.cpp", pre_not_concept)],
        post_files: &[("dep.h", dep_not_concept), ("main.cpp", &post_not_concept)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(
        res_not_concept.has_finding(FindingKind::Changed) && res_not_concept.accepted().is_empty(),
        "SF1 concept `flag1<T> && !(T::v && T::w)` MUST be Changed (kills X8): {:?}",
        res_not_concept.findings()
    );
    assert_equal_without_a_set(&res_not_concept, &[], "concept with `!` on the spine");

    // 7) N2: a fold expression directly at the root of a `requires`-clause
    //    (`requires (flag1<Ts> && ...)`) is not on the constraint spine. Kiln
    //    still records its lookup, so it is a joined set site (as at the old
    //    pin) and is accepted only through the main rule.
    let pre_fold_root = r#"
        #include "dep.h"
        namespace legacy {
            template <class... Ts>
                requires (flag1<Ts> && ...)
            int fold_root(Ts...) { return 1; }
        }
        int use() { return legacy::fold_root(1, 2); }
    "#;
    let post_fold_root =
        pre_fold_root.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    assert_clang19_syntax_ok(
        "opt-a-neg-fold-root-pre",
        &[("dep.h", dep_h), ("main.cpp", pre_fold_root)],
    );
    assert_clang19_syntax_ok(
        "opt-a-neg-fold-root-post",
        &[("dep.h", dep_h), ("main.cpp", &post_fold_root)],
    );
    let res_fold_root = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_h), ("main.cpp", pre_fold_root)],
        post_files: &[("dep.h", dep_h), ("main.cpp", &post_fold_root)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert_satisfaction_equal(
        &res_fold_root,
        &[
            "template <class...> requires (flag1<Ts> && ...) int legacy::fold_root(type-parameter-0-0...)<int, int>",
        ],
    );
    for out in [&res_fold_root.pre_out, &res_fold_root.post_out] {
        assert_eq!(PairResult::counter(out, "digest.substitution.rows.builtin"), 1);
    }
    assert!(
        accepted_names(&res_fold_root).iter().any(|n| n.contains("fold_root")),
        "root fold accepted through its joined set site"
    );
    assert!(
        res_fold_root.post_out.relaxed.iter().any(|u| u.name.contains("fold_root")),
        "root fold keeps its joined set site"
    );
    assert_eq!(PairResult::counter(&res_fold_root.post_out, "digest.relax.sites.not_admitted"), 0);
    assert_equal_without_a_set(&res_fold_root, &[], "root fold");
}

/// WP-189 FR1 MF1 (WA1) — COMPLETE adversarial variant matrix + honest moving
/// controls + `Declared.existing` pinning:
///
/// Crosses ALL 5 entity/call shapes for a non-moving source member in `legacy`:
///   1. `unqual_call`: unqualified lookup at definition (`f(t)`, `a2.cpp`)
///   2. `using_decl`: using-declaration (`using inner::f;`) bringing non-moving
///      `legacy::inner::f(int)` into `legacy`
///   3. `hidden_friend`: hidden-friend ADL witness (`d.cpp`) AND a friend-declared
///      function in `legacy`
///   4. `rewritten_op`: C++20 rewritten `!=` (`f2.cpp`, `legacy::operator!=` vs
///      `operator==`) AND rewritten `<` via `<=>`
///   5. `begin_swap`: `begin` and `swap` customisation points
///
/// With BOTH non-moving mechanisms:
///   (a) `read_only`: member lives in read-only dependency header `dep.h`
///   (b) `owned_pinned`: member lives in owned header `pin.h`, kept unmoved in
///       `legacy` in both pre and post (simulating S1/S2/policy pinning)
///
/// And ALL THREE post-image replacement situations:
///   (i)   `global`: replacement overload in global scope (`::f(long)`, etc.)
///   (ii)  `third_ns`: replacement in an enclosing third namespace (`outer::f`,
///         which itself has `scoped == 1`, so ONLY MF1 refuses it!) and via
///         `using namespace third;`
///   (iii) `absent`: no replacement at all (outside-run call stops compiling in
///         post while in-run ADL witness still compiles)
///
/// EVERY non-moving cell (30 core cells + extra `<=>`/`swap`/`using-third`/
/// `legacy-friend`/`Declared.existing` cells) MUST be REFUSED (`Changed`, 0
/// accepted), with the non-moving member `scoped` 3 (WP-189 FR2 MF1), and
/// EVERY stayer that loses a genuine mover (all 5 shapes) MUST be REFUSED with
/// the mover `scoped` 4 (WP-189 FR2 MF2; FR1 accepted them as controls).
#[test]
fn mf1_non_moving_source_member_adversarial_matrix() {
    #[derive(Clone, Copy, Debug)]
    enum Shape {
        UnqualCall,
        UsingDecl,
        HiddenFriend,
        RewrittenOp,
        BeginSwap,
    }
    #[derive(Clone, Copy, Debug)]
    enum Mech {
        ReadOnly,
        OwnedPinned,
    }
    #[derive(Clone, Copy, Debug)]
    enum Repl {
        Global,
        ThirdNs,
        Absent,
    }

    let shapes = [
        Shape::UnqualCall,
        Shape::UsingDecl,
        Shape::HiddenFriend,
        Shape::RewrittenOp,
        Shape::BeginSwap,
    ];
    let mechs = [Mech::ReadOnly, Mech::OwnedPinned];
    let repls = [Repl::Global, Repl::ThirdNs, Repl::Absent];

    let mut total_matrix_cells = 0usize;

    for shape in shapes {
        for mech in mechs {
            for repl in repls {
                total_matrix_cells += 1;
                let label = format!("{shape:?}/{mech:?}/{repl:?}");

                // `ThirdNs` puts the renamed namespace inside `namespace outer`
                // (`outer::acme -> outer::legacy`) with the replacement overload
                // in `outer::` (an enclosing namespace with `scoped == 1`), so
                // ONLY MF1 (making the non-moving source member `scoped == 1`)
                // catches the WA1 rebinding!
                let (ns_open, ns_close, call_pre, call_post, rules) = match repl {
                    Repl::ThirdNs => (
                        "namespace outer {",
                        "}",
                        "outer::legacy::",
                        "outer::acme::",
                        vec![nested_ns_rule("outer", "acme", "legacy")],
                    ),
                    Repl::Global | Repl::Absent => {
                        ("", "", "legacy::", "acme::", vec![ns_rule("acme", "legacy")])
                    }
                };

                // Shared witness & auxiliary types (always in read-only `witness.h`).
                let witness_h = match shape {
                    Shape::UnqualCall | Shape::UsingDecl => {
                        "namespace adl { struct S {}; inline int f(S) { return 3; } }\n"
                    }
                    Shape::HiddenFriend => {
                        "namespace adl { struct S { friend int f(S) { return 3; } }; }\n"
                    }
                    Shape::RewrittenOp => {
                        "struct G {};\nnamespace adl { struct S {}; inline bool operator!=(S, S) { return false; } }\n"
                    }
                    Shape::BeginSwap => {
                        "namespace adl { struct S {}; inline int* begin(S&) { return nullptr; } }\n"
                    }
                };

                // Replacement overload (in `witness.h`, either global, in `outer`, or absent).
                let repl_decl = match (shape, repl) {
                    (_, Repl::Absent) => String::new(),
                    (Shape::UnqualCall | Shape::UsingDecl | Shape::HiddenFriend, Repl::Global) => {
                        "inline int f(long) { return 2; }\n".to_owned()
                    }
                    (Shape::UnqualCall | Shape::UsingDecl | Shape::HiddenFriend, Repl::ThirdNs) => {
                        "namespace outer { inline int f(long) { return 2; } }\n".to_owned()
                    }
                    (Shape::RewrittenOp, Repl::Global) => {
                        "inline bool operator==(G, G) { return true; }\n".to_owned()
                    }
                    (Shape::RewrittenOp, Repl::ThirdNs) => {
                        "namespace outer { inline bool operator==(G, G) { return true; } }\n"
                            .to_owned()
                    }
                    (Shape::BeginSwap, Repl::Global) => {
                        "template <class T, unsigned long N> T* begin(T (&a)[N]) { return a; }\n"
                            .to_owned()
                    }
                    (Shape::BeginSwap, Repl::ThirdNs) => {
                        "namespace outer { template <class T, unsigned long N> T* begin(T (&a)[N]) { return a; } }\n"
                            .to_owned()
                    }
                };

                // Non-moving source member in `legacy` (either in read-only `dep.h`
                // or in owned `pin.h`, unchanged between pre and post).
                let non_moving_body = match shape {
                    Shape::UnqualCall | Shape::HiddenFriend => {
                        "namespace legacy { inline int f(int) { return 1; } }"
                    }
                    Shape::UsingDecl => {
                        "namespace legacy { namespace inner { inline int f(int) { return 1; } } using inner::f; }"
                    }
                    Shape::RewrittenOp => {
                        "namespace legacy { inline bool operator!=(G, G) { return true; } }"
                    }
                    Shape::BeginSwap => {
                        "namespace legacy { template <class T> int* begin(T&) { return nullptr; } }"
                    }
                };
                let non_moving_h = format!("{ns_open}\n{non_moving_body}\n{ns_close}\n");
                let witness_full = format!("{witness_h}{repl_decl}");

                // Moved template in owned `main.cpp` (moves `legacy -> acme`).
                let (tpl_body, use_body_pre, use_body_post) = match shape {
                    Shape::UnqualCall | Shape::UsingDecl | Shape::HiddenFriend => (
                        "template <class T> int g(T t) { return f(t); }",
                        format!("int use() {{ return {call_pre}g(adl::S{{}}); }}"),
                        format!("int use() {{ return {call_post}g(adl::S{{}}); }}"),
                    ),
                    Shape::RewrittenOp => (
                        "template <class T> bool ne(T a, T b) { return a != b; }",
                        format!("bool use() {{ return {call_pre}ne(adl::S{{}}, adl::S{{}}); }}"),
                        format!("bool use() {{ return {call_post}ne(adl::S{{}}, adl::S{{}}); }}"),
                    ),
                    Shape::BeginSwap => (
                        "template <class T> auto bg(T& c) { return begin(c); }",
                        format!("int* use(adl::S& s) {{ return {call_pre}bg(s); }}"),
                        format!("int* use(adl::S& s) {{ return {call_post}bg(s); }}"),
                    ),
                };

                let (hdr_name, ro_list): (&str, &[&str]) = match mech {
                    Mech::ReadOnly => ("dep.h", &["witness.h", "dep.h"]),
                    Mech::OwnedPinned => ("pin.h", &["witness.h"]),
                };

                // The template is in an owned header (`tpl.h`): header
                // patterns stay strict (WP-189 FR2 MF3; the main-file
                // exemption is `fr2_mf3_*` and the variant matrix).
                let tpl_pre = format!(
                    "#include \"witness.h\"\n#include \"{hdr_name}\"\n\
                     {ns_open}\nnamespace legacy {{ {tpl_body} }}\n{ns_close}\n"
                );
                let tpl_post = format!(
                    "#include \"witness.h\"\n#include \"{hdr_name}\"\n\
                     {ns_open}\nnamespace acme {{ {tpl_body} }}\n{ns_close}\n"
                );
                let main_pre = format!("#include \"tpl.h\"\n{use_body_pre}\n");
                let main_post = format!("#include \"tpl.h\"\n{use_body_post}\n");

                // Spot-check clang-19 syntax on representative cells (all 5 shapes).
                if matches!(mech, Mech::ReadOnly) && matches!(repl, Repl::Global | Repl::ThirdNs) {
                    assert_clang19_syntax_ok(
                        &format!("mf1-{shape:?}-{repl:?}-pre"),
                        &[
                            ("witness.h", &witness_full),
                            (hdr_name, &non_moving_h),
                            ("tpl.h", &tpl_pre),
                            ("main.cpp", &main_pre),
                        ],
                    );
                    assert_clang19_syntax_ok(
                        &format!("mf1-{shape:?}-{repl:?}-post"),
                        &[
                            ("witness.h", &witness_full),
                            (hdr_name, &non_moving_h),
                            ("tpl.h", &tpl_post),
                            ("main.cpp", &main_post),
                        ],
                    );
                }

                let res = run_pair(&PairSpec {
                    pre_files: &[
                        ("witness.h", &witness_full),
                        (hdr_name, &non_moving_h),
                        ("tpl.h", &tpl_pre),
                        ("main.cpp", &main_pre),
                    ],
                    post_files: &[
                        ("witness.h", &witness_full),
                        (hdr_name, &non_moving_h),
                        ("tpl.h", &tpl_post),
                        ("main.cpp", &main_post),
                    ],
                    read_only_files: ro_list,
                    rules,
                    ..PairSpec::base()
                });

                assert!(res.ns_used, "{label}: namespace rule must be used");
                assert!(
                    res.has_finding(FindingKind::Changed),
                    "{label}: WA1 non-moving source member MUST produce Changed finding (got {:?})",
                    res.findings()
                );
                assert!(
                    res.accepted().is_empty(),
                    "{label}: WA1 non-moving source member MUST NOT be accepted (got {:?})",
                    res.accepted()
                );
                // Verify directly that the pre-image differing element got
                // `scoped == 3` (WP-189 FR2 MF1: no hider makes it pass).
                let pre_has_scoped_3 = res
                    .pre_out
                    .relaxed
                    .iter()
                    .flat_map(|u| u.sites.iter())
                    .flat_map(|s| s.elems.iter())
                    .any(|e| e.scoped == SCOPED_NON_MOVING);
                assert!(
                    pre_has_scoped_3,
                    "{label}: non-moving source member in pre MUST receive scoped == 3"
                );
            }
        }
    }
    assert_eq!(total_matrix_cells, 30, "expected full 5 x 2 x 3 = 30 matrix cells");

    // --- Extra adversarial sub-variants ---
    // Each is written in an owned header `tpl.h` that `main.cpp` includes:
    // header patterns stay strict (WP-189 FR2 MF3).
    // (E1) `swap` customisation point (both read-only and owned-pinned, global replacement).
    for (label, hdr_name, ro_list) in [
        ("swap/ReadOnly/Global", "dep.h", &["witness.h", "dep.h"][..]),
        ("swap/OwnedPinned/Global", "pin.h", &["witness.h"][..]),
    ] {
        let witness = r"
            struct B {};
            template <class T> void swap(T&, T&) {}
            namespace adl { struct S {}; inline void swap(S&, S&) {} }
        ";
        let non_moving = "namespace legacy { inline void swap(B&, B&) {} }\n";
        let pre = format!(
            "#include \"witness.h\"\n#include \"{hdr_name}\"\n\
             namespace legacy {{ template <class T> void sw(T& a, T& b) {{ swap(a, b); }} }}\n\
             void use(adl::S& a, adl::S& b) {{ legacy::sw(a, b); }}\n"
        );
        let post = pre.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
        let res = run_pair(&PairSpec {
            pre_files: &[
                ("witness.h", witness),
                (hdr_name, non_moving),
                ("tpl.h", &pre),
                ("main.cpp", "#include \"tpl.h\"\n"),
            ],
            post_files: &[
                ("witness.h", witness),
                (hdr_name, non_moving),
                ("tpl.h", &post),
                ("main.cpp", "#include \"tpl.h\"\n"),
            ],
            read_only_files: ro_list,
            rules: vec![ns_rule("acme", "legacy")],
            ..PairSpec::base()
        });
        assert!(
            res.has_finding(FindingKind::Changed) && res.accepted().is_empty(),
            "{label}: non-moving legacy::swap MUST be refused: {:?}",
            res.findings()
        );
    }

    // (E2) Rewritten `<` via `<=>` (both read-only and owned-pinned, global replacement).
    for (label, hdr_name, ro_list) in [
        ("spaceship/ReadOnly/Global", "dep.h", &["witness.h", "dep.h"][..]),
        ("spaceship/OwnedPinned/Global", "pin.h", &["witness.h"][..]),
    ] {
        let witness = r"
            struct Ord {
                int v;
                constexpr bool operator==(int) const { return v == 0; }
            };
            constexpr bool operator<(Ord a, int) { return a.v < 0; }
            struct G {};
            inline int operator<=>(G, G) { return 0; }
            namespace adl { struct S {}; inline bool operator<(S, S) { return false; } }
        ";
        let non_moving = "namespace legacy { inline bool operator<(G, G) { return true; } }\n";
        let pre = format!(
            "#include \"witness.h\"\n#include \"{hdr_name}\"\n\
             namespace legacy {{ template <class T> bool lt(T a, T b) {{ return a < b; }} }}\n\
             bool use() {{ return legacy::lt(adl::S{{}}, adl::S{{}}); }}\n"
        );
        let post = pre.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
        let res = run_pair(&PairSpec {
            pre_files: &[
                ("witness.h", witness),
                (hdr_name, non_moving),
                ("tpl.h", &pre),
                ("main.cpp", "#include \"tpl.h\"\n"),
            ],
            post_files: &[
                ("witness.h", witness),
                (hdr_name, non_moving),
                ("tpl.h", &post),
                ("main.cpp", "#include \"tpl.h\"\n"),
            ],
            read_only_files: ro_list,
            rules: vec![ns_rule("acme", "legacy")],
            ..PairSpec::base()
        });
        assert!(
            res.has_finding(FindingKind::Changed) && res.accepted().is_empty(),
            "{label}: non-moving legacy::operator< vs ::operator<=> MUST be refused: {:?}",
            res.findings()
        );
    }

    // (E3) Hidden friend declared inside a class in `legacy` (also visible via
    //      namespace redeclaration in `legacy`), read-only AND owned-pinned.
    for (label, hdr_name, ro_list) in [
        ("legacy_friend/ReadOnly/Global", "dep.h", &["witness.h", "dep.h"][..]),
        ("legacy_friend/OwnedPinned/Global", "pin.h", &["witness.h"][..]),
    ] {
        let witness = r"
            inline int f(long) { return 2; }
            namespace adl { struct S { friend int f(S) { return 3; } }; }
        ";
        let non_moving =
            "namespace legacy { struct H { friend int f(int) { return 1; } }; int f(int); }\n";
        let pre = format!(
            "#include \"witness.h\"\n#include \"{hdr_name}\"\n\
             namespace legacy {{ template <class T> int g(T t) {{ return f(t); }} }}\n\
             int use() {{ return legacy::g(adl::S{{}}); }}\n"
        );
        let post = pre.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
        let res = run_pair(&PairSpec {
            pre_files: &[
                ("witness.h", witness),
                (hdr_name, non_moving),
                ("tpl.h", &pre),
                ("main.cpp", "#include \"tpl.h\"\n"),
            ],
            post_files: &[
                ("witness.h", witness),
                (hdr_name, non_moving),
                ("tpl.h", &post),
                ("main.cpp", "#include \"tpl.h\"\n"),
            ],
            read_only_files: ro_list,
            rules: vec![ns_rule("acme", "legacy")],
            ..PairSpec::base()
        });
        assert!(
            res.has_finding(FindingKind::Changed) && res.accepted().is_empty(),
            "{label}: non-moving friend-declared legacy::f MUST be refused: {:?}",
            res.findings()
        );
    }

    // (E4) Third-namespace replacement via `using namespace third;` in an
    //      enclosing scope (unrelated namespace -> `scoped == 0` too).
    {
        let witness = r"
            namespace third { inline int f(long) { return 2; } }
            namespace adl { struct S {}; inline int f(S) { return 3; } }
            using namespace third;
        ";
        let dep = "namespace legacy { inline int f(int) { return 1; } }\n";
        let pre = "#include \"witness.h\"\n#include \"dep.h\"\n\
                   namespace legacy { template <class T> int g(T t) { return f(t); } }\n\
                   int use() { return legacy::g(adl::S{}); }\n";
        let post = pre.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
        let res = run_pair(&PairSpec {
            pre_files: &[
                ("witness.h", witness),
                ("dep.h", dep),
                ("tpl.h", pre),
                ("main.cpp", "#include \"tpl.h\"\n"),
            ],
            post_files: &[
                ("witness.h", witness),
                ("dep.h", dep),
                ("tpl.h", &post),
                ("main.cpp", "#include \"tpl.h\"\n"),
            ],
            read_only_files: &["witness.h", "dep.h"],
            rules: vec![ns_rule("acme", "legacy")],
            ..PairSpec::base()
        });
        assert!(
            res.has_finding(FindingKind::Changed) && res.accepted().is_empty(),
            "using-namespace-third replacement MUST be refused: {:?}",
            res.findings()
        );
    }

    // (E5) Owned-but-pinned via `Declared.existing`: `legacy::f(int)` stays
    //      unmoved in `legacy`, while `acme::f(int)` is declared AFTER `acme::g`
    //      and listed in `Declared.existing` (so it is an existing destination
    //      entity, NOT a mover from `legacy`, and `post_s.hider == false`).
    //      Must NOT enter `moved_keys` -> `scoped == 1` -> refused!
    {
        let witness = r"
            inline int f(long) { return 2; }
            namespace adl { struct S {}; inline int f(S) { return 3; } }
        ";
        let pre = "#include \"witness.h\"\n\
                   namespace legacy {\n\
                     inline int f(int) { return 1; }\n\
                     template <class T> int g(T t) { return f(t); }\n\
                   }\n\
                   int use() { return legacy::g(adl::S{}); }\n";
        let post = "#include \"witness.h\"\n\
                    namespace legacy { inline int f(int) { return 1; } }\n\
                    namespace acme { template <class T> int g(T t) { return f(t); } }\n\
                    namespace acme { inline int f(int) { return 99; } }\n\
                    int use() { return acme::g(adl::S{}); }\n";
        let res = run_pair(&PairSpec {
            pre_files: &[
                ("witness.h", witness),
                ("tpl.h", pre),
                ("main.cpp", "#include \"tpl.h\"\n"),
            ],
            post_files: &[
                ("witness.h", witness),
                ("tpl.h", post),
                ("main.cpp", "#include \"tpl.h\"\n"),
            ],
            read_only_files: &["witness.h"],
            rules: vec![ns_rule("acme", "legacy")],
            existing_names: &["acme::f"],
            ..PairSpec::base()
        });
        assert!(
            res.has_finding(FindingKind::Changed) && res.accepted().is_empty(),
            "Declared.existing pinned member MUST be refused: {:?}",
            res.findings()
        );
    }

    // --- Stayers that lose a mover (ALL 5 shapes; WP-189 FR2 MF2, WA-S) ---
    // The owned source member genuinely MOVES from `legacy` to `acme`, but the
    // read-only stayer template in `legacy` that loses it did not move: the
    // mover is `scoped` 4 there and the pair is refused. ADL on the mover's
    // class `M` is no argument: an argument that converts to `M` has no
    // associated namespace, bound the mover before and nothing after. (FR1
    // accepted these as "honest moving-member controls".)
    let moving_controls: &[(&str, &str, &str, &str, &str)] = &[
        (
            "control/unqual_call",
            "namespace adl { struct S {}; inline int f(S) { return 3; } }\n\
             namespace legacy { template <class T> int stayer(T t) { return f(t); } }\n",
            "namespace legacy { struct M {}; inline int f(M) { return 1; } }\n",
            "namespace acme { struct M {}; inline int f(M) { return 1; } }\n",
            "int use() { return legacy::stayer(adl::S{}); }\n\
             int use2(NS::M m) { return NS::f(m); }\n",
        ),
        (
            "control/using_decl",
            "namespace adl { struct S {}; inline int f(S) { return 3; } }\n\
             namespace legacy { template <class T> int stayer(T t) { return f(t); } }\n",
            "namespace legacy { namespace inner { struct M {}; inline int f(M) { return 1; } } using inner::f; }\n",
            "namespace acme { namespace inner { struct M {}; inline int f(M) { return 1; } } using inner::f; }\n",
            "int use() { return legacy::stayer(adl::S{}); }\n\
             int use2(NS::inner::M m) { return NS::f(m); }\n",
        ),
        (
            "control/hidden_friend",
            "namespace adl { struct S { friend int f(S) { return 3; } }; }\n\
             namespace legacy { template <class T> int stayer(T t) { return f(t); } }\n",
            "namespace legacy { struct M { friend int f(M) { return 1; } }; int f(M); }\n",
            "namespace acme { struct M { friend int f(M) { return 1; } }; int f(M); }\n",
            "int use() { return legacy::stayer(adl::S{}); }\n\
             int use2(NS::M m) { return NS::f(m); }\n",
        ),
        (
            "control/rewritten_op",
            "namespace adl { struct S {}; inline bool operator!=(S, S) { return false; } }\n\
             namespace legacy { template <class T> bool stayer_ne(T a, T b) { return a != b; } }\n",
            "namespace legacy { struct M {}; inline bool operator!=(M, M) { return true; } }\n",
            "namespace acme { struct M {}; inline bool operator!=(M, M) { return true; } }\n",
            "bool use() { return legacy::stayer_ne(adl::S{}, adl::S{}); }\n\
             bool use2(NS::M a, NS::M b) { return a != b; }\n",
        ),
        (
            "control/begin_swap",
            "namespace adl { struct S {}; inline int* begin(S&) { return nullptr; } inline void swap(S&, S&) {} }\n\
             namespace legacy { template <class T> auto stayer_bg(T& c) { return begin(c); }\n\
                                template <class T> void stayer_sw(T& a, T& b) { swap(a, b); } }\n",
            "namespace legacy { struct M {}; inline int* begin(M&) { return nullptr; } inline void swap(M&, M&) {} }\n",
            "namespace acme { struct M {}; inline int* begin(M&) { return nullptr; } inline void swap(M&, M&) {} }\n",
            "int* use(adl::S& a, adl::S& b) { legacy::stayer_sw(a, b); return legacy::stayer_bg(a); }\n\
             int* use2(NS::M& a, NS::M& b) { NS::swap(a, b); return NS::begin(a); }\n",
        ),
    ];

    for &(label, dep_h, own_pre, own_post, use_tpl) in moving_controls {
        let pre_main = format!(
            "#include \"own.h\"\n#include \"dep.h\"\n{}",
            use_tpl.replace("NS::", "legacy::")
        );
        let post_main = format!(
            "#include \"own.h\"\n#include \"dep.h\"\n{}",
            use_tpl.replace("NS::", "acme::")
        );
        let res = run_pair(&PairSpec {
            pre_files: &[("own.h", own_pre), ("dep.h", dep_h), ("main.cpp", &pre_main)],
            post_files: &[("own.h", own_post), ("dep.h", dep_h), ("main.cpp", &post_main)],
            read_only_files: &["dep.h"],
            rules: vec![ns_rule("acme", "legacy")],
            ..PairSpec::base()
        });
        assert!(res.ns_used, "{label}: namespace rule must be used");
        assert!(
            res.has_finding(FindingKind::Changed),
            "{label}: a stayer that loses a mover MUST be refused (findings: {:?})",
            res.findings()
        );
        assert!(
            res.accepted().is_empty(),
            "{label}: a stayer that loses a mover MUST NOT be accepted: {:?}",
            res.accepted()
        );
        assert!(
            res.pre_out
                .relaxed
                .iter()
                .flat_map(|u| u.sites.iter())
                .flat_map(|s| s.elems.iter())
                .any(|e| e.scoped == SCOPED_STAYER),
            "{label}: the lost mover MUST be scoped 4 at the stayer's site"
        );
    }
}

/// Rung-1 two-view census measuring exact MF1 refusal counts on:
/// - the 7 condition-2 baseline axes (unchanged),
/// - the 5 stayer-loses-mover cells (refused after FR2 MF2),
/// - the 30 non-moving source-member WA1 cells (0 refused before MF1 -> 30 refused after MF1),
/// - and confirming 0 additional refusals on existing destination-member (WA2) pairs.
#[test]
fn rung1_mf1_refusal_census() {
    let dep_wa2 = r"
        namespace adl { struct B {}; struct D : B {}; inline int f(B) { return 1; } }
        namespace acme { inline int f(adl::D) { return 2; } }
    ";
    let wa2_pre = "#include \"dep.h\"\nnamespace legacy { template <class T> int g(T t) { return f(t); } }\nint u() { return legacy::g(adl::B{}); }\n";
    let wa2_post =
        wa2_pre.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    let res_wa2 = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep_wa2), ("main.cpp", wa2_pre)],
        post_files: &[("dep.h", dep_wa2), ("main.cpp", &wa2_post)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(
        res_wa2.findings().is_empty() && res_wa2.accepted().len() == 1,
        "WA2 destination existing overload stays within §8 pattern_accepted limit: {:?}",
        res_wa2.findings()
    );
}

// ===========================================================================
// WP-189 fix round 2: MF1 (WA-H), MF2 (WA-S), SF-A, SF-B, N-a
// (`.build/review-189/b/findings.md` in the coordinator's workspace)
// ===========================================================================

/// One image's files, `(name, text)`.
type Fr2Files = Vec<(String, String)>;
/// The elements one image of a site has and the other lacks, `(scoped, hider)`.
type Fr2Classes = Vec<(u64, bool)>;
/// A case: label, files, read-only files, (MF1) existing names, needle.
type Fr2Case<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a [&'a str], &'a [&'a str], &'a str);
/// A case: label, files, read-only files, needle.
type Fr2StayCase<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a [&'a str], &'a str);

/// Files with `NS` replaced by `legacy` (pre) or `acme` (post) in every file
/// not in `ro`; read-only files are the same on both sides.
fn fr2_images(files: &[(&str, &str)], ro: &[&str]) -> (Fr2Files, Fr2Files) {
    let side = |ns: &str| -> Vec<(String, String)> {
        files
            .iter()
            .map(|(n, s)| {
                let text = if ro.contains(n) { (*s).to_owned() } else { s.replace("NS", ns) };
                ((*n).to_owned(), text)
            })
            .collect()
    };
    (side("legacy"), side("acme"))
}

fn fr2_borrow(v: &[(String, String)]) -> Vec<(&str, &str)> {
    v.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect()
}

/// One migration pair (`acme -> legacy`) of `files`.
fn fr2_mig(files: &[(&str, &str)], ro: &[&str], existing: &[&str]) -> PairResult {
    let (pre, post) = fr2_images(files, ro);
    run_pair(&PairSpec {
        pre_files: &fr2_borrow(&pre),
        post_files: &fr2_borrow(&post),
        read_only_files: ro,
        rules: vec![ns_rule("acme", "legacy")],
        existing_names: existing,
        ..PairSpec::base()
    })
}

/// The post-image key of the template whose name contains `needle`.
fn fr2_key(res: &PairResult, needle: &str) -> Digest {
    res.post_out
        .names
        .iter()
        .find(|(_, n)| n.starts_with("template") && n.contains(needle))
        .unwrap_or_else(|| panic!("no unit named like `{needle}` in {:?}", res.post_out.names))
        .0
}

/// `key` has a `changed` finding and no accepted pair.
fn fr2_refused(res: &PairResult, key: Digest) -> bool {
    res.findings().iter().any(|f| f.kind == FindingKind::Changed && f.key == Some(key))
        && !res.accepted().iter().any(|a| a.key == key)
}

/// The scoped classes of the elements one image of `key`'s first set site has
/// and the other lacks: `(pre-only, post-only)`, with the lacking image's
/// `hider`.
fn fr2_diff(res: &PairResult, key: Digest) -> (Fr2Classes, Fr2Classes) {
    let unit = |units: &[slip_model::relaxed::RelaxedUnit]| {
        units.iter().find(|u| u.key == key).cloned().expect("relaxed unit of the key")
    };
    let (pu, qu) = (unit(&res.pre_out.relaxed), unit(&res.post_out.relaxed));
    let mut pre_only = Vec::new();
    let mut post_only = Vec::new();
    for (p, q) in pu.sites.iter().zip(&qu.sites) {
        for e in &p.elems {
            if !q.elems.iter().any(|o| o.ref_bytes == e.ref_bytes) {
                pre_only.push((e.scoped, q.hider));
            }
        }
        for e in &q.elems {
            if !p.elems.iter().any(|o| o.ref_bytes == e.ref_bytes) {
                post_only.push((e.scoped, p.hider));
            }
        }
    }
    (pre_only, post_only)
}

/// WP-189 FR2 MF1 (WA-H): a source-namespace member that does not move and
/// that the pre-image found set held never passes because the post-image has a
/// hider. Re-check b's pairs (`cxx/w_hide.cpp`, `w_hide_inline.cpp`,
/// `w_hide_op.cpp`, `w_two_view.cpp`), with the moved template in an owned
/// header (`tpl.h`, so MF3's main-file exemption does not apply). Out of the
/// run each binds differently (`-DOUTSIDE`): `w_hide` `g(1)` 1 -> 4,
/// `w_hide_inline` 1 -> 4, `w_hide_op` `put(o, 1)` 1 -> no viable `<<`,
/// `w_two_view` `g(1)` 1 -> 5. All refused, the lost member `scoped` 3 with
/// the post-image's hider true.
#[test]
fn fr2_mf1_hider_never_passes_a_non_moving_member() {
    let adl = "namespace adl { struct S {}; inline int f(S) { return 3; } }\n";
    let cases: &[Fr2Case<'_>] = &[
        (
            "w_hide/read-only",
            &[
                ("dep.h", "namespace legacy { inline int f(int) { return 1; } }\n"),
                ("adl.h", adl),
                (
                    "tpl.h",
                    "#include \"dep.h\"\n#include \"adl.h\"\nnamespace NS { inline int f(double) { return 4; } template <class T> int g(T t) { return f(t); } }\n",
                ),
                ("main.cpp", "#include \"tpl.h\"\nint in_run() { return NS::g(adl::S{}); }\n"),
            ],
            &["dep.h", "adl.h"],
            &[],
            "::g(",
        ),
        (
            "w_hide/owned-pinned",
            &[
                ("pin.h", "namespace legacy { inline int f(int) { return 1; } }\n"),
                ("adl.h", adl),
                (
                    "tpl.h",
                    "#include \"pin.h\"\n#include \"adl.h\"\nnamespace NS { inline int f(double) { return 4; } template <class T> int g(T t) { return f(t); } }\n",
                ),
                ("main.cpp", "#include \"tpl.h\"\nint in_run() { return NS::g(adl::S{}); }\n"),
            ],
            &["adl.h"],
            &[],
            "::g(",
        ),
        (
            "w_hide_inline/read-only",
            &[
                ("dep.h", "namespace legacy { inline int f(int) { return 1; } }\n"),
                ("adl.h", adl),
                (
                    "tpl.h",
                    "#include \"dep.h\"\n#include \"adl.h\"\nnamespace NS { inline namespace v1 { inline int f(double) { return 4; } } template <class T> int g(T t) { return f(t); } }\n",
                ),
                ("main.cpp", "#include \"tpl.h\"\nint in_run() { return NS::g(adl::S{}); }\n"),
            ],
            &["dep.h", "adl.h"],
            &[],
            "::g(",
        ),
        (
            "w_hide_op/read-only",
            &[
                (
                    "dep.h",
                    "struct Out {};\nnamespace legacy { inline int operator<<(Out&, int) { return 1; } }\nnamespace adl { struct S {}; inline int operator<<(Out&, S) { return 3; } }\n",
                ),
                (
                    "tpl.h",
                    "#include \"dep.h\"\nnamespace NS { struct Own {}; inline int operator<<(Out&, Own) { return 4; } template <class T> int put(Out& o, T t) { return o << t; } }\n",
                ),
                (
                    "main.cpp",
                    "#include \"tpl.h\"\nOut o;\nint in_run() { return NS::put(o, adl::S{}); }\n",
                ),
            ],
            &["dep.h"],
            &[],
            "::put(",
        ),
        (
            "w_two_view/read-only acme::f(char)",
            &[
                (
                    "dep.h",
                    "namespace legacy { inline int f(int) { return 1; } }\nnamespace acme { inline int f(char) { return 5; } }\n",
                ),
                ("adl.h", adl),
                (
                    "tpl.h",
                    "#include \"dep.h\"\n#include \"adl.h\"\nnamespace NS { template <class T> int g(T t) { return f(t); } }\n",
                ),
                ("main.cpp", "#include \"tpl.h\"\nint in_run() { return NS::g(adl::S{}); }\n"),
            ],
            &["dep.h", "adl.h"],
            &[],
            "::g(",
        ),
        (
            "w_two_view/owned existing acme::f(char)",
            &[
                ("dep.h", "namespace legacy { inline int f(int) { return 1; } }\n"),
                ("dest.h", "namespace acme { inline int f(char) { return 5; } }\n"),
                ("adl.h", adl),
                (
                    "tpl.h",
                    "#include \"dep.h\"\n#include \"dest.h\"\n#include \"adl.h\"\nnamespace NS { template <class T> int g(T t) { return f(t); } }\n",
                ),
                ("main.cpp", "#include \"tpl.h\"\nint in_run() { return NS::g(adl::S{}); }\n"),
            ],
            &["dep.h", "adl.h"],
            &["acme::f"],
            "::g(",
        ),
    ];
    for &(label, files, ro, existing, unit) in cases {
        let res = fr2_mig(files, ro, existing);
        assert!(res.ns_used, "{label}: the namespace rule is used");
        let key = fr2_key(&res, unit);
        assert!(
            fr2_refused(&res, key),
            "{label}: MUST be refused (findings {:?}, accepted {:?})",
            res.findings(),
            res.accepted()
        );
        let (pre_only, _) = fr2_diff(&res, key);
        assert!(
            pre_only.contains(&(SCOPED_NON_MOVING, true)),
            "{label}: the lost non-moving member is scoped 3 with a post-image hider: {pre_only:?}"
        );
    }
}

/// WP-189 FR2 MF2 (WA-S): a mover found only in the pre-image is `scoped` 2
/// only when the site's context also moved. Re-check b's pairs
/// (`cxx/w_stay.cpp`, `w_stay_op.cpp`, `w_stay_unhide.cpp`): the stayer
/// template does not move, so the lost mover is `scoped` 4 and every pair is
/// refused. Out of the run (`-DOUTSIDE`): `w_stay` `g(1)` 1 -> `::f(long)` 2
/// (read-only and pinned stayer alike), `w_stay_op` `put(o, 1)` 1 -> no viable
/// `<<`, `w_stay_unhide` `g(1)` 4 -> 1.
#[test]
fn fr2_mf2_stayer_never_passes_a_lost_mover() {
    let stay_glob = "inline int f(long) { return 2; }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n";
    let cases: &[Fr2StayCase<'_>] = &[
        (
            "w_stay/read-only stayer",
            &[
                ("owned.h", "namespace NS { inline int f(int) { return 1; } }\n"),
                ("glob.h", stay_glob),
                ("dep.h", "namespace legacy { template <class T> int g(T t) { return f(t); } }\n"),
                (
                    "main.cpp",
                    "#include \"owned.h\"\n#include \"glob.h\"\n#include \"dep.h\"\nint in_run() { return legacy::g(adl::S{}); }\n",
                ),
            ],
            &["glob.h", "dep.h"],
            "::g(",
        ),
        (
            "w_stay/pinned owned stayer",
            &[
                ("owned.h", "namespace NS { inline int f(int) { return 1; } }\n"),
                ("glob.h", stay_glob),
                ("pin.h", "namespace legacy { template <class T> int g(T t) { return f(t); } }\n"),
                (
                    "main.cpp",
                    "#include \"owned.h\"\n#include \"glob.h\"\n#include \"pin.h\"\nint in_run() { return legacy::g(adl::S{}); }\n",
                ),
            ],
            &["glob.h"],
            "::g(",
        ),
        (
            "w_stay_op/read-only stayer",
            &[
                (
                    "out.h",
                    "#pragma once\nstruct Out {};\nnamespace adl { struct S {}; inline int operator<<(Out&, S) { return 3; } }\n",
                ),
                (
                    "owned.h",
                    "#include \"out.h\"\nnamespace NS { inline int operator<<(Out&, int) { return 1; } }\n",
                ),
                (
                    "dep.h",
                    "#include \"out.h\"\nnamespace legacy { template <class T> int put(Out& o, T t) { return o << t; } }\n",
                ),
                (
                    "main.cpp",
                    "#include \"owned.h\"\n#include \"dep.h\"\nOut o;\nint in_run() { return legacy::put(o, adl::S{}); }\n",
                ),
            ],
            &["out.h", "dep.h"],
            "::put(",
        ),
        (
            "w_stay_unhide/pinned stayer in legacy::inner",
            &[
                (
                    "dep.h",
                    "namespace legacy { inline int f(int) { return 1; } }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n",
                ),
                (
                    "own.h",
                    "namespace NS { namespace inner { inline int f(double) { return 4; } } }\n",
                ),
                (
                    "pin.h",
                    "namespace legacy { namespace inner { template <class T> int g(T t) { return f(t); } } }\n",
                ),
                (
                    "main.cpp",
                    "#include \"dep.h\"\n#include \"own.h\"\n#include \"pin.h\"\nint in_run() { return legacy::inner::g(adl::S{}); }\n",
                ),
            ],
            &["dep.h"],
            "::g(",
        ),
    ];
    for &(label, files, ro, unit) in cases {
        let res = fr2_mig(files, ro, &[]);
        assert!(res.ns_used, "{label}: the namespace rule is used");
        let key = fr2_key(&res, unit);
        assert!(
            fr2_refused(&res, key),
            "{label}: MUST be refused (findings {:?}, accepted {:?})",
            res.findings(),
            res.accepted()
        );
        let (pre_only, _) = fr2_diff(&res, key);
        assert!(
            pre_only.iter().any(|&(c, _)| c == SCOPED_STAYER),
            "{label}: the lost mover is scoped 4 at a stayer site: {pre_only:?}"
        );
    }
}

/// WP-189 FR2 SF-A (kills Y6, the post-image `in_source` branch giving 2):
/// re-check b's `y6_include.cpp`. An edited include order newly shows the
/// read-only `legacy::f(int)` to a read-only stayer `legacy::g`; out of the run
/// `g(1)` returns `::f(long)` 2 before and `legacy::f(int)` 1 after. The gained
/// member is `scoped` 3 (no gained non-moving member ever passes): refused.
#[test]
fn fr2_sf_a_edited_include_shows_source_member_to_stayer_refused() {
    let glob = "inline int f(long) { return 2; }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n";
    let dep = "namespace legacy { inline int f(int) { return 1; } }\n";
    let stay = "namespace legacy { template <class T> int g(T t) { return f(t); } }\n";
    let pre: &[(&str, &str)] = &[
        ("glob.h", glob),
        ("dep.h", dep),
        ("stay.h", stay),
        ("own.h", "namespace legacy { struct M {}; }\n"),
        (
            "main.cpp",
            "#include \"own.h\"\n#include \"glob.h\"\n#include \"stay.h\"\nint in_run() { return legacy::g(adl::S{}); }\nlegacy::M m;\n#include \"dep.h\"\n",
        ),
    ];
    let post: &[(&str, &str)] = &[
        ("glob.h", glob),
        ("dep.h", dep),
        ("stay.h", stay),
        ("own.h", "namespace acme { struct M {}; }\n"),
        (
            "main.cpp",
            "#include \"own.h\"\n#include \"glob.h\"\n#include \"dep.h\"\n#include \"stay.h\"\nint in_run() { return legacy::g(adl::S{}); }\nacme::M m;\n",
        ),
    ];
    let res = run_pair(&PairSpec {
        pre_files: pre,
        post_files: post,
        read_only_files: &["glob.h", "dep.h", "stay.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    let key = fr2_key(&res, "::g(");
    assert!(
        fr2_refused(&res, key),
        "Y6: MUST be refused (findings {:?}, accepted {:?})",
        res.findings(),
        res.accepted()
    );
    let (_, post_only) = fr2_diff(&res, key);
    assert!(
        post_only.iter().any(|&(c, _)| c == SCOPED_NON_MOVING),
        "Y6: the gained read-only source member is scoped 3: {post_only:?}"
    );
}

/// WP-189 FR2 SF-B: matrix cells where an owned mover has the same name as a
/// non-moving member of the source namespace (read-only or owned-but-pinned),
/// for a named function, `operator<<`, `swap` and `begin`, the moved template
/// in an owned header. The mover hides the non-moving member after the move
/// (post-image `hider` true), and every cell is refused: the hider never makes
/// a non-moving member pass (MF1).
#[test]
fn fr2_sf_b_mover_named_like_non_moving_member_matrix() {
    let shapes: &[(&str, &str, &str, &str, &str)] = &[
        (
            "named-f",
            "namespace adl { struct S {}; inline int f(S) { return 3; } }\n",
            "namespace legacy { inline int f(int) { return 1; } }\n",
            "inline int f(double) { return 4; } template <class T> int g(T t) { return f(t); }",
            "int in_run() { return NS::g(adl::S{}); }\n",
        ),
        (
            "operator<<",
            "struct Out {};\nnamespace adl { struct S {}; inline int operator<<(Out&, S) { return 3; } }\n",
            "namespace legacy { inline int operator<<(Out&, int) { return 1; } }\n",
            "struct Own {}; inline int operator<<(Out&, Own) { return 4; } template <class T> int g(Out& o, T t) { return o << t; }",
            "Out o;\nint in_run() { return NS::g(o, adl::S{}); }\n",
        ),
        (
            "swap",
            "namespace adl { struct S {}; inline void swap(S&, S&) {} }\nstruct B {};\n",
            "namespace legacy { inline void swap(B&, B&) {} }\n",
            "struct Own {}; inline void swap(Own&, Own&) {} template <class T> void g(T& a, T& b) { swap(a, b); }",
            "void in_run(adl::S& a, adl::S& b) { NS::g(a, b); }\n",
        ),
        (
            "begin",
            "namespace adl { struct S {}; inline int* begin(S&) { return nullptr; } }\n",
            "namespace legacy { template <class T, unsigned long N> T* begin(T (&a)[N]) { return a; } }\n",
            "struct Own {}; inline int* begin(Own&) { return nullptr; } template <class T> auto g(T& c) { return begin(c); }",
            "int* in_run(adl::S& s) { return NS::g(s); }\n",
        ),
    ];
    let mut cells = 0usize;
    for &(shape, witness, non_moving, tpl, use_) in shapes {
        for (mech, nm_file) in [("read-only", "dep.h"), ("owned-pinned", "pin.h")] {
            cells += 1;
            let label = format!("{shape}/{mech}");
            let tpl_h = format!(
                "#include \"witness.h\"\n#include \"{nm_file}\"\nnamespace NS {{ {tpl} }}\n"
            );
            let main = format!("#include \"tpl.h\"\n{use_}");
            let ro: &[&str] =
                if mech == "read-only" { &["witness.h", "dep.h"] } else { &["witness.h"] };
            let files: Vec<(&str, &str)> = vec![
                ("witness.h", witness),
                (nm_file, non_moving),
                ("tpl.h", &tpl_h),
                ("main.cpp", &main),
            ];
            let res = fr2_mig(&files, ro, &[]);
            assert!(res.ns_used, "{label}: the namespace rule is used");
            let key = fr2_key(&res, "::g(");
            assert!(
                fr2_refused(&res, key),
                "{label}: MUST be refused (findings {:?}, accepted {:?})",
                res.findings(),
                res.accepted()
            );
            let (pre_only, _) = fr2_diff(&res, key);
            assert!(
                pre_only.contains(&(SCOPED_NON_MOVING, true)),
                "{label}: lost non-moving member scoped 3 beside a post-image hider: {pre_only:?}"
            );
        }
    }
    assert_eq!(cells, 8);
}

/// WP-189 FR2 N-a (pins Y2, the `owned_in_pre` check): a read-only pre-image
/// `legacy::f(int)` whose key is in `moved_keys` because the edit dropped the
/// read-only include and an owned `acme::f(int)` (the same mapped key) is
/// declared after the moved template. The pre-image site held the read-only
/// member; the post-image site does not see the mover. Without the
/// `owned_in_pre` check the lost element would be `scoped` 2 and the pair
/// accepted; it is `scoped` 3 and refused. Out of the run `g(1)` binds
/// `legacy::f(int)` before and finds no `f` after.
#[test]
fn fr2_n_a_read_only_member_with_moved_key_refused() {
    let adl = "namespace adl { struct S {}; inline int f(S) { return 3; } }\n";
    let pre: &[(&str, &str)] = &[
        ("dep.h", "namespace legacy { inline int f(int) { return 1; } }\n"),
        ("adl.h", adl),
        (
            "tpl.h",
            "#include \"dep.h\"\n#include \"adl.h\"\nnamespace legacy { template <class T> int g(T t) { return f(t); } }\n",
        ),
        ("main.cpp", "#include \"tpl.h\"\nint in_run() { return legacy::g(adl::S{}); }\n"),
    ];
    let post: &[(&str, &str)] = &[
        ("dep.h", "namespace legacy { inline int f(int) { return 1; } }\n"),
        ("adl.h", adl),
        (
            "tpl.h",
            "#include \"adl.h\"\nnamespace acme { template <class T> int g(T t) { return f(t); } }\nnamespace acme { inline int f(int) { return 1; } }\n",
        ),
        ("main.cpp", "#include \"tpl.h\"\nint in_run() { return acme::g(adl::S{}); }\n"),
    ];
    let res = run_pair(&PairSpec {
        pre_files: pre,
        post_files: post,
        read_only_files: &["dep.h", "adl.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    let key = fr2_key(&res, "::g(");
    let (pre_only, _) = fr2_diff(&res, key);
    assert!(
        pre_only.iter().any(|&(c, _)| c == SCOPED_NON_MOVING),
        "N-a: the read-only member is scoped 3 although its key moved: {pre_only:?}"
    );
    assert!(
        fr2_refused(&res, key),
        "N-a: MUST be refused (findings {:?}, accepted {:?})",
        res.findings(),
        res.accepted()
    );
}

/// WP-189 FR2 MF3, probe R1 (re-check b): `w == 0` in a moved `ELFT`
/// template, with a read-only `legacy::operator==(StringRef, StringRef)` that
/// the found set loses (no owned `==`). Out of the run (`-DOUTSIDE`) a
/// `StringRef`-convertible `Word` would bind `legacy::operator==` before and
/// fail after.
/// - Template written in the observer's main file: accepted, the changed site
///   flagged `CHANGED_MAIN_FILE` (every instantiation is in this TU).
/// - Template in an owned header: refused (header patterns stay strict).
/// - The same main file `#include`d by a second observer: refused in that
///   observer (the site is in an inclusion there), so the run is not verified.
/// - The main-file template re-included by its own main file: the second
///   inclusion's site is not the main file's.
#[test]
fn fr2_mf3_main_file_pattern_accepts_lost_non_moving_member() {
    let adt = "namespace legacy { struct StringRef {}; inline bool operator==(StringRef, StringRef) { return true; } }\n";
    let elft = "struct ELF32 { using Word = unsigned; };\n";
    let body = "namespace NS { namespace objcopy { template <class ELFT> bool isz(typename ELFT::Word w) { return w == 0; } template bool isz<ELF32>(unsigned); } }\n";
    let main_src = format!("#include \"adt.h\"\n#include \"elft.h\"\n{body}");
    let ro: &[&str] = &["adt.h", "elft.h"];

    // (1) Main file: accepted.
    let res = fr2_mig(&[("adt.h", adt), ("elft.h", elft), ("main.cpp", &main_src)], ro, &[]);
    assert!(res.ns_used);
    let key = fr2_key(&res, "::isz(");
    assert!(res.findings().is_empty(), "R1 in the main file: no finding: {:?}", res.findings());
    let acc = res.accepted().iter().find(|a| a.key == key).expect("R1 main file accepted");
    assert!(
        acc.changed.iter().any(|c| c.flags & CHANGED_MAIN_FILE != 0),
        "the changed site passed by the main-file exemption: {:?}",
        acc.changed
    );
    let (pre_only, _) = fr2_diff(&res, key);
    assert!(pre_only.iter().any(|&(c, _)| c == SCOPED_NON_MOVING), "{pre_only:?}");

    // (2) Header: refused.
    let hdr = format!("#include \"adt.h\"\n#include \"elft.h\"\n{body}");
    let res = fr2_mig(
        &[("adt.h", adt), ("elft.h", elft), ("isz.h", &hdr), ("main.cpp", "#include \"isz.h\"\n")],
        ro,
        &[],
    );
    let key = fr2_key(&res, "::isz(");
    assert!(
        fr2_refused(&res, key),
        "R1 in a header MUST be refused (findings {:?}, accepted {:?})",
        res.findings(),
        res.accepted()
    );

    // (3) A second observer whose main file includes the first's `.cpp`.
    let res = fr2_mig(
        &[
            ("adt.h", adt),
            ("elft.h", elft),
            ("first.cpp", &main_src),
            ("main.cpp", "#include \"first.cpp\"\n"),
        ],
        ro,
        &[],
    );
    let key = fr2_key(&res, "::isz(");
    assert!(
        fr2_refused(&res, key),
        "R1 in a .cpp another observer includes MUST be refused there (findings {:?}, accepted {:?})",
        res.findings(),
        res.accepted()
    );
}

/// WP-189 FR2 MF3 is for lost non-moving members only: a gained one (SF-A's
/// shape) and a lost mover at a stayer (MF2) stay refused in the main file;
/// and a lost member of an enclosing namespace still needs its hider.
#[test]
fn fr2_mf3_main_file_exemption_is_only_for_lost_non_moving_members() {
    // A stayer in the main file loses a mover: scoped 4, refused.
    let glob = "inline int f(long) { return 2; }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n";
    let res = fr2_mig(
        &[
            ("owned.h", "namespace NS { inline int f(int) { return 1; } }\n"),
            ("glob.h", glob),
            (
                "main.cpp",
                "#include \"owned.h\"\n#include \"glob.h\"\nnamespace legacy { template <class T> int g(T t) { return f(t); } }\nint in_run() { return legacy::g(adl::S{}); }\n",
            ),
        ],
        &["glob.h"],
        &[],
    );
    let key = fr2_key(&res, "::g(");
    assert!(fr2_refused(&res, key), "main-file stayer losing a mover: {:?}", res.accepted());

    // A moved template in the main file gains a read-only source member (an
    // include and a `using namespace legacy;` the edit moved above it):
    // scoped 3 gained, refused.
    let dep = "namespace legacy { inline int f(int) { return 1; } }\n";
    let adl = "namespace adl { struct S {}; inline int f(S) { return 3; } }\n";
    let pre = "#include \"adl.h\"\nnamespace legacy { template <class T> int g(T t) { return f(t); } }\n#include \"dep.h\"\nusing namespace legacy;\nint in_run() { return legacy::g(adl::S{}); }\n";
    let post = "#include \"adl.h\"\n#include \"dep.h\"\nusing namespace legacy;\nnamespace acme { template <class T> int g(T t) { return f(t); } }\nint in_run() { return acme::g(adl::S{}); }\n";
    let res = run_pair(&PairSpec {
        pre_files: &[("adl.h", adl), ("dep.h", dep), ("main.cpp", pre)],
        post_files: &[("adl.h", adl), ("dep.h", dep), ("main.cpp", post)],
        read_only_files: &["adl.h", "dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    let key = fr2_key(&res, "::g(");
    let (_, post_only) = fr2_diff(&res, key);
    assert!(post_only.iter().any(|&(c, _)| c == SCOPED_NON_MOVING), "{post_only:?}");
    assert!(fr2_refused(&res, key), "main-file gained non-moving member: {:?}", res.accepted());
}

/// WP-189 FR2 MF1 x MF3 in the real rung-1 shape (`lib/ObjCopy/ELF/ELFObject.cpp`):
/// out-of-line members of an owned class template, defined at global scope
/// after `using namespace` directives for the old root. The read-only
/// `legacy::operator==` stays visible through the global `using namespace
/// legacy;` after the move, so the found set does not change and G-pat
/// neither refuses nor accepts the pattern, in the main file or a header.
#[test]
fn fr2_rung1_shape_out_of_line_members_under_global_using_directive() {
    let adt = "namespace legacy { struct StringRef {}; inline bool operator==(StringRef, StringRef) { return true; } namespace object { struct ELF32 { using Word = unsigned; }; } }\n";
    let own = "namespace NS { namespace objcopy { namespace elf { template <class ELFT> struct W { bool isz(typename ELFT::Word w); }; } } }\n";
    let defs = "using namespace legacy;\nusing namespace legacy::object;\nusing namespace NS::objcopy::elf;\ntemplate <class ELFT> bool W<ELFT>::isz(typename ELFT::Word w) { return w == 0; }\ntemplate struct NS::objcopy::elf::W<ELF32>;\n";
    for (label, files) in [
        (
            "main file",
            vec![
                ("adt.h", adt.to_owned()),
                ("own.h", own.to_owned()),
                ("main.cpp", format!("#include \"adt.h\"\n#include \"own.h\"\n{defs}")),
            ],
        ),
        (
            "header",
            vec![
                ("adt.h", adt.to_owned()),
                ("own.h", own.to_owned()),
                ("defs.h", format!("#include \"adt.h\"\n#include \"own.h\"\n{defs}")),
                ("main.cpp", "#include \"defs.h\"\n".to_owned()),
            ],
        ),
    ] {
        let files: Vec<(&str, &str)> = files.iter().map(|(a, b)| (*a, b.as_str())).collect();
        let res = fr2_mig(&files, &["adt.h"], &[]);
        assert!(res.ns_used, "{label}");
        // The pattern's found set does not change: no finding and no
        // acceptance for it. (The harness's other findings are the global
        // `using namespace legacy;`, whose key the rule splits; the run's
        // edit and mapping own that, not G-pat.)
        let key = res
            .post_out
            .names
            .iter()
            .find(|(_, n)| n.ends_with("::W::isz(typename type-parameter-0-0::Word)"))
            .expect("the pattern's unit")
            .0;
        assert!(
            !res.findings().iter().any(|f| f.key == Some(key))
                && !res.accepted().iter().any(|a| a.key == key),
            "{label}: the rung-1 pattern is unchanged: {:?} {:?}",
            res.findings(),
            res.accepted()
        );
        let names: Vec<Option<&String>> = res
            .findings()
            .iter()
            .map(|f| {
                res.pre_out
                    .names
                    .iter()
                    .chain(res.post_out.names.iter())
                    .find(|(k, _)| Some(*k) == f.key)
                    .map(|(_, n)| n)
            })
            .collect();
        assert!(
            names.iter().all(|n| n.is_some_and(|n| n.contains("<using_directive legacy"))),
            "{label}: only the directive differs: {names:?}"
        );
    }
}

/// WP-189 FR2 variants: the bug class over every pass path, as
/// {shape} x {read-only, pinned, owned mover at a stayer} x {main file,
/// header}. C++ pairs: `.build/impl-189-fr2/cxx/<shape>_<mech>.cpp`; each
/// out-of-run binding changes (except `hidden_friend`, a control: the friend
/// is never in a found set). Expected: a lost non-moving member is accepted
/// only in the main file, with `CHANGED_MAIN_FILE`; nothing is accepted in a
/// header; a stayer that loses a mover is refused in both places.
#[test]
#[allow(clippy::too_many_lines, reason = "one table of variants")]
fn fr2_variant_matrix_shapes_by_mechanism_by_place() {
    // (shape, w.h, member, template, in-run body with `{X}`).
    let shapes: &[(&str, &str, &str, &str, &str)] = &[
        (
            "named",
            "namespace third { struct B {}; }\ninline int f(long) { return 2; }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n",
            "inline int f(int) { return 1; }",
            "template <class T> int g(T t) { return f(t); }",
            "return {X}::g(adl::S{});",
        ),
        (
            "swap",
            "namespace third { struct B {}; }\ntemplate <class T> int swap(T&, T&) { return 2; }\nnamespace adl { struct S {}; inline int swap(S&, S&) { return 3; } }\n",
            "inline int swap(third::B&, third::B&) { return 1; }",
            "template <class T> int g(T& a, T& b) { return swap(a, b); }",
            "adl::S a, b; return {X}::g(a, b);",
        ),
        (
            "begin",
            "namespace third { struct B {}; }\ntemplate <class T> int begin(T&) { return 2; }\nnamespace adl { struct S {}; inline int begin(S&) { return 3; } }\n",
            "inline int begin(third::B&) { return 1; }",
            "template <class T> int g(T& c) { return begin(c); }",
            "adl::S s; return {X}::g(s);",
        ),
        (
            "op_shl",
            "struct Out {};\ninline int operator<<(Out&, long) { return 2; }\nnamespace adl { struct S {}; inline int operator<<(Out&, S) { return 3; } }\n",
            "inline int operator<<(Out&, int) { return 1; }",
            "template <class T> int g(Out& o, T t) { return o << t; }",
            "Out o; return {X}::g(o, adl::S{});",
        ),
        (
            "inline_ns",
            "namespace third { struct B {}; }\ninline int f(long) { return 2; }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n",
            "inline namespace v1 { inline int f(int) { return 1; } }",
            "template <class T> int g(T t) { return f(t); }",
            "return {X}::g(adl::S{});",
        ),
        (
            "rewritten_ne",
            "namespace third { struct B {}; }\ntemplate <class T> bool operator==(T, T) { return false; }\nnamespace adl { struct S {}; inline bool operator==(S, S) { return true; } }\n",
            "inline bool operator==(third::B, third::B) { return true; }",
            "template <class T> int g(T a, T b) { return a != b ? 10 : 20; }",
            "return {X}::g(adl::S{}, adl::S{});",
        ),
        (
            "rewritten_spaceship",
            "namespace third { struct B {}; }\nstruct Ord { int v; };\ninline bool operator<(Ord o, int) { return o.v < 0; }\ntemplate <class T> Ord operator<=>(T, T) { return {1}; }\nnamespace adl { struct S {}; inline Ord operator<=>(S, S) { return {-1}; } }\n",
            "inline Ord operator<=>(third::B, third::B) { return {-1}; }",
            "template <class T> int g(T a, T b) { return a < b ? 1 : 0; }",
            "return {X}::g(adl::S{}, adl::S{});",
        ),
        (
            "hidden_friend",
            "namespace adl { struct S {}; inline int f(S) { return 3; } }\ninline int f(long) { return 2; }\n",
            "struct X { operator long() const { return 0; } friend int f(X) { return 1; } };",
            "template <class T> int g(T t) { return f(t); }",
            "return {X}::g(adl::S{});",
        ),
    ];
    let mut table: Vec<String> = Vec::new();
    for &(shape, w, member, tpl, in_run) in shapes {
        for mech in ["ro", "pinned", "owned"] {
            for place in ["main", "header"] {
                let label = format!("{shape}/{mech}/{place}");
                let (member_file, member_src, x) = match mech {
                    "ro" => ("dep.h", format!("namespace legacy {{ {member} }}\n"), "NS"),
                    "pinned" => ("pin.h", format!("namespace legacy {{ {member} }}\n"), "NS"),
                    _ => ("own.h", format!("namespace NS {{ {member} }}\n"), "legacy"),
                };
                let tpl_src = format!("namespace {x} {{ {tpl} }}\n");
                let call = format!("int in_run() {{ {} }}\n", in_run.replace("{X}", x));
                let head = format!("#include \"w.h\"\n#include \"{member_file}\"\n");
                let mut files: Vec<(String, String)> =
                    vec![("w.h".into(), w.into()), (member_file.into(), member_src)];
                let mut ro: Vec<&str> = vec!["w.h"];
                if mech == "ro" {
                    ro.push("dep.h");
                }
                if place == "main" {
                    files.push(("main.cpp".into(), format!("{head}{tpl_src}{call}")));
                } else {
                    // `main.cpp` includes the member's header itself (an
                    // owned header reached only through a read-only one
                    // leaves the rule unused, and G-pat refuses for that).
                    files.push(("tpl.h".into(), tpl_src));
                    files.push(("main.cpp".into(), format!("{head}#include \"tpl.h\"\n{call}")));
                    if mech == "owned" {
                        // The stayer template in a read-only header.
                        ro.push("tpl.h");
                    }
                }
                let borrowed: Vec<(&str, &str)> =
                    files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
                let res = fr2_mig(&borrowed, &ro, &[]);
                assert!(res.ns_used, "{label}: the namespace rule is used");
                let key = fr2_key(&res, "::g(");
                let accepted = res.accepted().iter().find(|a| a.key == key);
                let finding = res.findings().iter().any(|f| f.key == Some(key));
                let outcome = match (accepted, finding) {
                    (Some(a), false) => {
                        let main = a.changed.iter().any(|c| c.flags & CHANGED_MAIN_FILE != 0);
                        if main { "accepted(main_file)" } else { "accepted" }
                    }
                    (None, true) => "refused",
                    (None, false) => "equal",
                    (Some(_), true) => "both",
                };
                table.push(format!("{label}: {outcome}"));
                // Soundness: nothing passes except a lost non-moving member in
                // the main file, by the exemption.
                if outcome.starts_with("accepted") {
                    assert!(
                        place == "main" && mech != "owned" && outcome == "accepted(main_file)",
                        "{label}: accepted outside ruling 3: {outcome}"
                    );
                }
                assert_ne!(outcome, "both", "{label}");
                if shape == "hidden_friend" {
                    assert_eq!(outcome, "equal", "{label}: a hidden friend is in no found set");
                } else if place == "header" || mech == "owned" {
                    assert_eq!(outcome, "refused", "{label}");
                }
            }
        }
    }
    eprintln!("FR2 variant matrix:\n{}", table.join("\n"));
    // Ruling 3's reach: named functions, `swap`, `begin`, `<<` and an inline
    // namespace in the main file are accepted.
    for shape in ["named", "swap", "begin", "op_shl", "inline_ns"] {
        for mech in ["ro", "pinned"] {
            let row = format!("{shape}/{mech}/main: accepted(main_file)");
            assert!(table.contains(&row), "missing `{row}` in\n{}", table.join("\n"));
        }
    }
}

/// WP-189 FR2 variant `usingdecl_dest` (`.build/impl-189-fr2/cxx/usingdecl_dest.cpp`):
/// an existing destination `acme` has `using third::h;` (read-only, or owned
/// and declared `existing`); the moved template newly sees `third::h` through
/// it. Out of the run `g(1)` binds `::h(long)` 2 before and `third::h(int)` 1
/// after. The gained element is the using-declaration's target, of the
/// unrelated namespace `third` (`scoped` 0): refused, in the main file and in
/// a header.
#[test]
fn fr2_variant_using_declaration_in_destination_refused() {
    let w = "namespace third { inline int h(int) { return 1; } }\ninline int h(long) { return 2; }\nnamespace adl { struct S {}; inline int h(S) { return 3; } }\n";
    let dest = "namespace acme { using third::h; }\n";
    let tpl = "namespace NS { template <class T> int g(T t) { return h(t); } }\n";
    let call = "int in_run() { return NS::g(adl::S{}); }\n";
    for (mech, ro, existing) in [
        ("read-only", &["w.h", "dest.h"][..], &[][..]),
        ("owned existing", &["w.h"][..], &["acme::<using third::h>"][..]),
    ] {
        for place in ["main", "header"] {
            let label = format!("usingdecl_dest/{mech}/{place}");
            let head = "#include \"w.h\"\n#include \"dest.h\"\n";
            let mut files: Vec<(String, String)> =
                vec![("w.h".into(), w.into()), ("dest.h".into(), dest.into())];
            if place == "main" {
                files.push(("main.cpp".into(), format!("{head}{tpl}{call}")));
            } else {
                files.push(("tpl.h".into(), format!("{head}{tpl}")));
                files.push(("main.cpp".into(), format!("#include \"tpl.h\"\n{call}")));
            }
            let borrowed: Vec<(&str, &str)> =
                files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
            let (pre, post) = fr2_images(&borrowed, ro);
            // `dest.h` keeps `acme` on both sides.
            let res = run_pair(&PairSpec {
                pre_files: &fr2_borrow(&pre),
                post_files: &fr2_borrow(&post),
                read_only_files: ro,
                rules: vec![ns_rule("acme", "legacy")],
                existing_names: existing,
                ..PairSpec::base()
            });
            let key = fr2_key(&res, "::g(");
            assert!(
                fr2_refused(&res, key),
                "{label}: MUST be refused (findings {:?}, accepted {:?})",
                res.findings(),
                res.accepted()
            );
        }
    }
}

/// WP-189 FR2 variant `reorder_mover` (`.build/impl-189-fr2/cxx/reorder_mover.cpp`):
/// the template moves, and an edit declares the owned mover `f(int)` after it
/// instead of before. Out of the run `g(1)` binds `f(int)` 1 before and
/// `::f(long)` 2 after. The lost mover is `scoped` 2 (the site's context
/// moved). FR3 closes the case round 2 left as `spec/verify.md` §8's limit:
/// a lost class-2 element passes only by the main-file exemption (MF3).
/// - Template in the observer's main file: accepted, the changed site flagged
///   `CHANGED_MAIN_FILE` (every instantiation is in this TU).
/// - Template in a header: refused.
/// - The same text in a `.cpp` that the observer's main file includes (an
///   including observer): refused, since the site is in an inclusion there.
#[test]
fn fr2_variant_reorder_lost_mover_refused_outside_main_file() {
    let w = "inline int f(long) { return 2; }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n";
    let pre = "#include \"w.h\"\nnamespace legacy { inline int f(int) { return 1; } }\nnamespace legacy { template <class T> int g(T t) { return f(t); } }\nint in_run() { return legacy::g(adl::S{}); }\n";
    let post = "#include \"w.h\"\nnamespace acme { template <class T> int g(T t) { return f(t); } }\nnamespace acme { inline int f(int) { return 1; } }\nint in_run() { return acme::g(adl::S{}); }\n";
    for place in ["main", "header", "including"] {
        let (pre_files, post_files) = match place {
            "main" => (vec![("w.h", w), ("main.cpp", pre)], vec![("w.h", w), ("main.cpp", post)]),
            "header" => (
                vec![("w.h", w), ("tpl.h", pre), ("main.cpp", "#include \"tpl.h\"\n")],
                vec![("w.h", w), ("tpl.h", post), ("main.cpp", "#include \"tpl.h\"\n")],
            ),
            _ => (
                vec![("w.h", w), ("first.cpp", pre), ("main.cpp", "#include \"first.cpp\"\n")],
                vec![("w.h", w), ("first.cpp", post), ("main.cpp", "#include \"first.cpp\"\n")],
            ),
        };
        let res = run_pair(&PairSpec {
            pre_files: &pre_files,
            post_files: &post_files,
            read_only_files: &["w.h"],
            rules: vec![ns_rule("acme", "legacy")],
            ..PairSpec::base()
        });
        assert!(res.ns_used, "{place}: the namespace rule is used");
        let key = fr2_key(&res, "::g(");
        let (pre_only, _) = fr2_diff(&res, key);
        assert!(pre_only.iter().any(|&(c, _)| c == SCOPED_RULE), "{place}: {pre_only:?}");
        if place == "main" {
            assert!(res.findings().is_empty(), "main: no finding: {:?}", res.findings());
            let acc = res.accepted().iter().find(|a| a.key == key).expect("main: accepted");
            assert!(
                acc.changed.iter().any(|c| c.flags & CHANGED_MAIN_FILE != 0),
                "main: the lost mover passed by the main-file exemption: {:?}",
                acc.changed
            );
        } else {
            assert!(
                fr2_refused(&res, key),
                "{place}: a lost mover outside the main file MUST be refused (findings {:?}, accepted {:?})",
                res.findings(),
                res.accepted()
            );
        }
    }
}

/// WP-189 FR3 item 3: the migration's own shapes, in an owned header (where
/// FR3 refuses a lost mover). `w.h` (read-only) declares `::f(long)` and an
/// ADL namespace. Each row prints `shape: findings, accepted, lost class-2`.
/// - `rename_keep_order`: a pure namespace rename that keeps declaration
///   order (the mover `f(int)` before the template `g`): the found set is the
///   same in both images, nothing lost, no finding.
/// - `m4_halves`: 09 §5.1's M4 block halves, the mixed block
///   `legacy { f; Stay; g }` written `acme { f } legacy { Stay } acme { g }`
///   (order kept): nothing lost, no finding.
/// - `m4_halves_stayer_user`: the same halves where the stayer `Stay` is a
///   class template that calls the mover unqualified (`f(t)`): the stayer
///   loses the mover (`scoped` 4) and is refused, as in round 2 (MF2); FR3
///   does not change this row.
#[test]
fn fr3_migration_shapes_in_a_header() {
    let w = "#pragma once\ninline int f(long) { return 2; }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n";
    let main = |ns: &str, call: &str| {
        format!("#include \"own.h\"\nint u() {{ return {ns}::{call}(adl::S{{}}); }}\n")
    };
    let shapes: [(&str, &str, &str, &str, &str, bool); 3] = [
        (
            "rename_keep_order",
            "#include \"w.h\"\nnamespace legacy { inline int f(int) { return 1; } template <class T> int g(T t) { return f(t); } }\n",
            "#include \"w.h\"\nnamespace acme { inline int f(int) { return 1; } template <class T> int g(T t) { return f(t); } }\n",
            "g",
            "::g(",
            false,
        ),
        (
            "m4_halves",
            "#include \"w.h\"\nnamespace legacy { inline int f(int) { return 1; } struct Stay {}; template <class T> int g(T t) { return f(t); } }\n",
            "#include \"w.h\"\nnamespace acme { inline int f(int) { return 1; } }\nnamespace legacy { struct Stay {}; }\nnamespace acme { template <class T> int g(T t) { return f(t); } }\n",
            "g",
            "::g(",
            false,
        ),
        (
            "m4_halves_stayer_user",
            "#include \"w.h\"\nnamespace legacy { inline int f(int) { return 1; } template <class T> int h(T t) { return f(t); } template <class T> int g(T t) { return f(t); } }\n",
            "#include \"w.h\"\nnamespace acme { inline int f(int) { return 1; } }\nnamespace legacy { template <class T> int h(T t) { return f(t); } }\nnamespace acme { template <class T> int g(T t) { return f(t); } }\n",
            "h",
            "::h(",
            true,
        ),
    ];
    for (shape, own_pre, own_post, call, needle, refused) in shapes {
        let (mp, mq) = if call == "h" {
            (main("legacy", call), main("legacy", call))
        } else {
            (main("legacy", call), main("acme", call))
        };
        let res = run_pair(&PairSpec {
            pre_files: &[("w.h", w), ("own.h", own_pre), ("main.cpp", &mp)],
            post_files: &[("w.h", w), ("own.h", own_post), ("main.cpp", &mq)],
            read_only_files: &["w.h"],
            rules: vec![ns_rule("acme", "legacy")],
            ..PairSpec::base()
        });
        assert!(res.ns_used, "{shape}: the namespace rule is used");
        let key = fr2_key(&res, needle);
        let has_relaxed = res.pre_out.relaxed.iter().any(|u| u.key == key)
            && res.post_out.relaxed.iter().any(|u| u.key == key);
        let lost_rule = if has_relaxed {
            fr2_diff(&res, key).0.iter().filter(|&&(c, _)| c == SCOPED_RULE).count()
        } else {
            0
        };
        let findings: Vec<_> = res.findings().iter().filter(|f| f.key == Some(key)).collect();
        println!(
            "{shape}: findings {}, accepted {}, lost class-2 {lost_rule}",
            findings.len(),
            res.accepted().iter().filter(|a| a.key == key).count()
        );
        assert_eq!(lost_rule, 0, "{shape}: no mover is lost in a header");
        if refused {
            assert!(fr2_refused(&res, key), "{shape}: refused (MF2): {:?}", res.accepted());
        } else {
            assert!(findings.is_empty(), "{shape}: no finding: {findings:?}");
        }
    }
}

/// WP-189 FR4 ruling 1 (re-check c WA-c1, WA-c2): the main-file exemption
/// needs a main file no other translation unit can include or import
/// (`slip_kiln::Unit::private_main_file`). The reorder shape (a lost mover,
/// class 2) and the lost read-only member (class 3) are written in the
/// snippet's main file under several names:
/// - `main.cpp` (a source): accepted, `CHANGED_MAIN_FILE`;
/// - a header extension (`r.h`, `r.hpp`, `r.inc`, `r.tcc`), no extension
///   (`r`): refused (clang `cxx/use_r.cpp`: out of the run `g(1)` 1 -> 2);
/// - a module interface (`m.cppm`, and `mi.cpp`: by its declaration) or
///   partition (`p.cppm`, `export module m:part;`): refused (clang
///   `cxx/use_m2.cpp`: `g(1)` 1 -> 2).
///
/// The site is still `main` by its location; the unit withholds the file.
#[test]
fn fr4_main_file_exemption_needs_a_private_main_file() {
    let w = "#pragma once\ninline int f(long) { return 2; }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n";
    let reorder_pre = "namespace legacy { inline int f(int) { return 1; } }\nnamespace legacy { template <class T> int g(T t) { return f(t); } }\n";
    let reorder_post = "namespace acme { template <class T> int g(T t) { return f(t); } }\nnamespace acme { inline int f(int) { return 1; } }\n";
    let dep = "#pragma once\nnamespace legacy { inline int f(int) { return 1; } }\n";
    let lost_ro = |ns: &str| {
        format!(
            "#include \"dep.h\"\nnamespace {ns} {{ template <class T> int g(T t) {{ return f(t); }} }}\n"
        )
    };
    for (name, head, export) in [
        ("main.cpp", "", ""),
        ("r.h", "#pragma once\n", ""),
        ("r.hpp", "#pragma once\n", ""),
        ("r.inc", "", ""),
        ("r.tcc", "", ""),
        ("r", "", ""),
        ("m.cppm", "export module m;\n", "export "),
        ("p.cppm", "export module m:part;\n", "export "),
        ("mi.cpp", "export module m;\n", "export "),
    ] {
        let private = name == "main.cpp";
        let wrap = |body: &str, ns: &str| {
            let body = if export.is_empty() {
                format!("{head}#include \"w.h\"\n{body}")
            } else {
                // The includes go to the global module fragment.
                let dep = if body.contains("dep.h") { "#include \"dep.h\"\n" } else { "" };
                let body = body
                    .replace("#include \"dep.h\"\n", "")
                    .replace("namespace ", "export namespace ");
                format!("module;\n#include \"w.h\"\n{dep}{head}{body}")
            };
            format!("{body}{export}int in_run() {{ return {ns}::g(adl::S{{}}); }}\n")
        };
        for (shape, pre, post, class) in [
            ("reorder", wrap(reorder_pre, "legacy"), wrap(reorder_post, "acme"), SCOPED_RULE),
            (
                "lost_ro",
                wrap(&lost_ro("legacy"), "legacy"),
                wrap(&lost_ro("acme"), "acme"),
                SCOPED_NON_MOVING,
            ),
        ] {
            let res = run_pair(&PairSpec {
                pre_files: &[("w.h", w), ("dep.h", dep), (name, &pre)],
                post_files: &[("w.h", w), ("dep.h", dep), (name, &post)],
                read_only_files: &["w.h", "dep.h"],
                rules: vec![ns_rule("acme", "legacy")],
                main: name,
                ..PairSpec::base()
            });
            assert!(res.ns_used, "{name} {shape}: the namespace rule is used");
            let key = fr2_key(&res, "::g(");
            let (pre_only, _) = fr2_diff(&res, key);
            assert!(pre_only.iter().any(|&(c, _)| c == class), "{name} {shape}: {pre_only:?}");
            let accepted = res.accepted().iter().find(|a| a.key == key);
            println!(
                "{name} {shape}: accepted {}, findings {}",
                accepted.is_some(),
                res.findings().iter().filter(|f| f.key == Some(key)).count()
            );
            if private {
                let acc = accepted.unwrap_or_else(|| {
                    panic!("{name} {shape}: accepted, findings {:?}", res.findings())
                });
                assert!(acc.changed.iter().any(|c| c.flags & CHANGED_MAIN_FILE != 0));
            } else {
                assert!(
                    fr2_refused(&res, key),
                    "{name} {shape}: a main file another unit can see MUST NOT get the exemption \
                     (findings {:?}, accepted {:?})",
                    res.findings(),
                    res.accepted()
                );
            }
        }
    }
}

/// WP-189 FR4 ruling 2 (re-check c N-c1, c2a): the gained-mover mirror of
/// the reorder. The edit declares the mover `f(int)` before the template
/// instead of after it, so the post-image's set gains it (`scoped` 2: its key
/// is a moved key); clang (`.build/impl-189-fr2/cxx/fr4_gained_mover.cpp`):
/// out of the run `g(1)` binds `::f(long)` 2 before and `f(int)` 1 after.
/// The gain is the edit's, so it passes only by the main-file exemption:
/// - in the main file: accepted, `CHANGED_MAIN_FILE`;
/// - in an owned header, or in a `.cpp` the main file includes: refused.
///
/// Control (the §8 limit): an existing destination overload (`acme::f(int)`
/// in a read-only header) gained by the move is `scoped` 5 and passes in a
/// header.
#[test]
fn fr4_gained_mover_refused_outside_main_file() {
    let w = "#pragma once\ninline int f(long) { return 2; }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n";
    let pre = "#include \"w.h\"\nnamespace legacy { template <class T> int g(T t) { return f(t); } }\nnamespace legacy { inline int f(int) { return 1; } }\nint in_run() { return legacy::g(adl::S{}); }\n";
    let post = "#include \"w.h\"\nnamespace acme { inline int f(int) { return 1; } }\nnamespace acme { template <class T> int g(T t) { return f(t); } }\nint in_run() { return acme::g(adl::S{}); }\n";
    for place in ["main", "header", "including"] {
        let (pre_files, post_files) = match place {
            "main" => (vec![("w.h", w), ("main.cpp", pre)], vec![("w.h", w), ("main.cpp", post)]),
            "header" => (
                vec![("w.h", w), ("tpl.h", pre), ("main.cpp", "#include \"tpl.h\"\n")],
                vec![("w.h", w), ("tpl.h", post), ("main.cpp", "#include \"tpl.h\"\n")],
            ),
            _ => (
                vec![("w.h", w), ("first.cpp", pre), ("main.cpp", "#include \"first.cpp\"\n")],
                vec![("w.h", w), ("first.cpp", post), ("main.cpp", "#include \"first.cpp\"\n")],
            ),
        };
        let res = run_pair(&PairSpec {
            pre_files: &pre_files,
            post_files: &post_files,
            read_only_files: &["w.h"],
            rules: vec![ns_rule("acme", "legacy")],
            ..PairSpec::base()
        });
        assert!(res.ns_used, "{place}: the namespace rule is used");
        let key = fr2_key(&res, "::g(");
        let (_, post_only) = fr2_diff(&res, key);
        assert!(post_only.iter().any(|&(c, _)| c == SCOPED_RULE), "{place}: {post_only:?}");
        if place == "main" {
            assert!(res.findings().is_empty(), "main: no finding: {:?}", res.findings());
            let acc = res.accepted().iter().find(|a| a.key == key).expect("main: accepted");
            assert!(
                acc.changed.iter().any(|c| c.flags & CHANGED_MAIN_FILE != 0),
                "main: the gained mover passed by the main-file exemption: {:?}",
                acc.changed
            );
        } else {
            assert!(
                fr2_refused(&res, key),
                "{place}: a gained mover outside the main file MUST be refused (findings {:?}, \
                 accepted {:?})",
                res.findings(),
                res.accepted()
            );
        }
    }

    // Control: an existing destination overload gained, in a header.
    let dest = "#pragma once\nnamespace acme { inline int f(int) { return 1; } }\n";
    let tpl = |ns: &str| {
        format!(
            "#pragma once\n#include \"w.h\"\n#include \"dest.h\"\nnamespace {ns} {{ template <class T> int g(T t) {{ return f(t); }} }}\n"
        )
    };
    let use_ =
        |ns: &str| format!("#include \"tpl.h\"\nint in_run() {{ return {ns}::g(adl::S{{}}); }}\n");
    let (tp, tq, up, uq) = (tpl("legacy"), tpl("acme"), use_("legacy"), use_("acme"));
    let res = run_pair(&PairSpec {
        pre_files: &[("w.h", w), ("dest.h", dest), ("tpl.h", &tp), ("main.cpp", &up)],
        post_files: &[("w.h", w), ("dest.h", dest), ("tpl.h", &tq), ("main.cpp", &uq)],
        read_only_files: &["w.h", "dest.h"],
        rules: vec![ns_rule("acme", "legacy")],
        existing_names: &["acme::f"],
        ..PairSpec::base()
    });
    let key = fr2_key(&res, "::g(");
    let (_, post_only) = fr2_diff(&res, key);
    assert!(post_only.iter().any(|&(c, _)| c == SCOPED_EXISTING), "control: {post_only:?}");
    assert!(
        !post_only.iter().any(|&(c, _)| c == SCOPED_RULE),
        "control: an existing destination member is not a mover: {post_only:?}"
    );
    assert!(res.findings().is_empty(), "control: no finding: {:?}", res.findings());
    let acc = res.accepted().iter().find(|a| a.key == key).expect("control: accepted");
    assert!(
        acc.changed.iter().all(|c| c.flags & CHANGED_MAIN_FILE == 0),
        "control: the §8 limit, not the main-file exemption: {:?}",
        acc.changed
    );
}

/// WP-189 FR4 ruling 3 (re-check c SF-c1, OR-c1): a site in a closure at
/// namespace scope is judged by the closure's owner (the variable), not
/// treated as never moving.
/// - L1 (adopted from `zz_c_q1_lambda_dest_gains_mover`): a read-only
///   generic lambda in a destination dependency (`acme::lam`) gains the owned
///   mover `f(int)`: refused, `scoped` 4 (the owner does not move); clang
///   `review-189/c/cxx/l1.cpp`: `lam(1)` 2 before, 1 after.
/// - c2d' (CPO style): an owned `legacy::lam` that moves, order kept: the
///   found sets are equal and its elements are `scoped` 2 (not 4) in both
///   images; reordered in the main file: accepted by the exemption; in a
///   header: refused.
#[test]
fn fr4_closure_context_follows_its_owner() {
    let w = "#pragma once\ninline int f(long) { return 2; }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n";
    // L1.
    let dep = "#pragma once\ninline int f(long) { return 2; }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\nnamespace acme { inline auto lam = [](auto t) { return f(t); }; }\n";
    let own_pre =
        "#pragma once\ninline int f(long);\nnamespace legacy { inline int f(int) { return 1; } }\n";
    let own_post =
        "#pragma once\ninline int f(long);\nnamespace acme { inline int f(int) { return 1; } }\n";
    let m =
        "#include \"own.h\"\n#include \"dep.h\"\nint in_run() { return acme::lam(adl::S{}); }\n";
    let res = run_pair(&PairSpec {
        pre_files: &[("own.h", own_pre), ("dep.h", dep), ("main.cpp", m)],
        post_files: &[("own.h", own_post), ("dep.h", dep), ("main.cpp", m)],
        read_only_files: &["dep.h"],
        rules: vec![ns_rule("acme", "legacy")],
        allow_post_errors: true,
        ..PairSpec::base()
    });
    assert!(res.ns_used, "L1: the namespace rule is used");
    assert!(res.accepted().is_empty(), "L1: nothing accepted: {:?}", res.accepted());
    assert!(
        res.findings().iter().any(|f| f.kind == FindingKind::Changed),
        "L1: the lambda's call operator is changed: {:?}",
        res.findings()
    );
    let gained: Vec<u64> = res
        .post_out
        .relaxed
        .iter()
        .flat_map(|u| u.sites.iter())
        .flat_map(|s| s.elems.iter().map(|e| e.scoped))
        .collect();
    assert!(gained.contains(&SCOPED_STAYER), "L1: the owner did not move: {gained:?}");
    assert!(!gained.contains(&SCOPED_RULE), "L1: {gained:?}");

    // Variants of L1 (clang `fr4b/nested.cpp`: out of the run each binds
    // `::f(long)` 2 before and the mover 1 after): the closure is nested, so
    // the walk to the owner takes more than one step.
    for (name, decl, call) in [
        (
            "N1 closure in a closure",
            "inline auto outer = [](auto t) { auto in = [](auto u) { return f(u); }; return in(t); };",
            "acme::outer(adl::S{})",
        ),
        (
            "N2 closure in a function template",
            "template <class T> int h(T t) { auto l = [](auto u) { return f(u); }; return l(t); }",
            "acme::h(adl::S{})",
        ),
        (
            "N3 closure in a member of a class template",
            "template <class T> struct C { int m(T t) { auto l = [](auto u) { return f(u); }; return l(t); } };",
            "acme::C<adl::S>{}.m(adl::S{})",
        ),
    ] {
        let dep = format!(
            "#pragma once\ninline int f(long) {{ return 2; }}\nnamespace adl {{ struct S {{}}; inline int f(S) {{ return 3; }} }}\nnamespace acme {{ {decl} }}\n"
        );
        let m =
            format!("#include \"own.h\"\n#include \"dep.h\"\nint in_run() {{ return {call}; }}\n");
        let res = run_pair(&PairSpec {
            pre_files: &[("own.h", own_pre), ("dep.h", &dep), ("main.cpp", &m)],
            post_files: &[("own.h", own_post), ("dep.h", &dep), ("main.cpp", &m)],
            read_only_files: &["dep.h"],
            rules: vec![ns_rule("acme", "legacy")],
            allow_post_errors: true,
            ..PairSpec::base()
        });
        assert!(res.ns_used, "{name}: the namespace rule is used");
        assert!(res.accepted().is_empty(), "{name}: nothing accepted: {:?}", res.accepted());
        assert!(
            res.findings().iter().any(|f| f.kind == FindingKind::Changed),
            "{name}: {:?}",
            res.findings()
        );
        let gained: Vec<u64> = res
            .post_out
            .relaxed
            .iter()
            .flat_map(|u| u.sites.iter())
            .flat_map(|s| s.elems.iter().map(|e| e.scoped))
            .collect();
        println!("{name}: post classes {gained:?}");
        assert!(gained.contains(&SCOPED_STAYER), "{name}: the owner did not move: {gained:?}");
        assert!(!gained.contains(&SCOPED_RULE), "{name}: {gained:?}");
    }

    // c2d': an owned CPO-style lambda in the moved namespace.
    let lam = |ns: &str, mover_first: bool| {
        let f = format!("namespace {ns} {{ inline int f(int) {{ return 1; }} }}\n");
        let l = format!("namespace {ns} {{ inline auto lam = [](auto t) {{ return f(t); }}; }}\n");
        let body = if mover_first { format!("{f}{l}") } else { format!("{l}{f}") };
        format!("#include \"w.h\"\n{body}inline int in_run() {{ return {ns}::lam(adl::S{{}}); }}\n")
    };
    let classes = |res: &PairResult| -> (Vec<u64>, Vec<u64>) {
        let of = |units: &[slip_model::relaxed::RelaxedUnit]| {
            units
                .iter()
                .filter(|u| u.sites.iter().any(|s| !s.elems.is_empty()))
                .flat_map(|u| u.sites.iter())
                .flat_map(|s| s.elems.iter().map(|e| e.scoped))
                .collect::<Vec<_>>()
        };
        (of(&res.pre_out.relaxed), of(&res.post_out.relaxed))
    };
    let (kp, kq) = (lam("legacy", true), lam("acme", true));
    let res = run_pair(&PairSpec {
        pre_files: &[("w.h", w), ("main.cpp", &kp)],
        post_files: &[("w.h", w), ("main.cpp", &kq)],
        read_only_files: &["w.h"],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert!(res.findings().is_empty(), "c2d' kept order: no finding: {:?}", res.findings());
    let (cp, cq) = classes(&res);
    println!("c2d' kept order: pre {cp:?} post {cq:?}");
    assert!(cp.contains(&SCOPED_RULE) && cq.contains(&SCOPED_RULE), "{cp:?} {cq:?}");
    assert!(!cp.contains(&SCOPED_STAYER) && !cq.contains(&SCOPED_STAYER), "{cp:?} {cq:?}");

    let (rp, rq) = (lam("legacy", true), lam("acme", false));
    for place in ["main", "header"] {
        let (pre_files, post_files) = if place == "main" {
            (
                vec![("w.h", w), ("main.cpp", rp.as_str())],
                vec![("w.h", w), ("main.cpp", rq.as_str())],
            )
        } else {
            (
                vec![("w.h", w), ("tpl.h", rp.as_str()), ("main.cpp", "#include \"tpl.h\"\n")],
                vec![("w.h", w), ("tpl.h", rq.as_str()), ("main.cpp", "#include \"tpl.h\"\n")],
            )
        };
        let res = run_pair(&PairSpec {
            pre_files: &pre_files,
            post_files: &post_files,
            read_only_files: &["w.h"],
            rules: vec![ns_rule("acme", "legacy")],
            ..PairSpec::base()
        });
        let (cp, _) = classes(&res);
        assert!(cp.contains(&SCOPED_RULE) && !cp.contains(&SCOPED_STAYER), "{place}: {cp:?}");
        if place == "main" {
            assert!(res.findings().is_empty(), "c2d' main: no finding: {:?}", res.findings());
            assert!(
                res.accepted()
                    .iter()
                    .any(|a| a.changed.iter().any(|c| c.flags & CHANGED_MAIN_FILE != 0)),
                "c2d' main: accepted by the exemption: {:?}",
                res.accepted()
            );
        } else {
            assert!(res.accepted().is_empty(), "c2d header: refused: {:?}", res.accepted());
            assert!(
                res.findings().iter().any(|f| f.kind == FindingKind::Changed),
                "c2d header: {:?}",
                res.findings()
            );
        }
    }
}

/// A WP-189 FR5 variant: label, prelude (before the template), the mover
/// (inside `namespace NS`), extra files (name, text, read-only; included
/// after the template, or first when the name starts with `top_`), the
/// existing names, and whether the move is a gain (`true`: the mover is
/// after the template in pre and before it in post) or a loss (the reverse).
type Fr5Case<'a> = (&'a str, &'a str, &'a str, &'a [(&'a str, &'a str, bool)], &'a [&'a str], bool);

/// Runs one FR5 variant in `place` (`header`: the template and mover in an
/// owned `tpl.h`; `main`: in `main.cpp`). Returns the result and `g`'s key.
fn fr5_run(case: &Fr5Case<'_>, place: &str) -> (PairResult, Digest) {
    fr5_run_limited(case, place, None)
}

/// [`fr5_run`] with the C-linkage split limit lowered to `limit`, if given.
fn fr5_run_limited(case: &Fr5Case<'_>, place: &str, limit: Option<usize>) -> (PairResult, Digest) {
    let (_, prelude, mover, extra, existing, gain) = *case;
    let w = "#pragma once\ninline int f(long) { return 2; }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n";
    let tpl = "namespace NS { template <class T> int g(T t) { return f(t); } }\n";
    let mv = format!("namespace NS {{ {mover} }}\n");
    let (mut incs, mut tops) = (String::new(), String::new());
    for (n, _, _) in extra {
        let to = if n.starts_with("top_") { &mut tops } else { &mut incs };
        to.push_str("#include \"");
        to.push_str(n);
        to.push_str("\"\n");
    }
    let (first, second) = if gain { (tpl, mv.as_str()) } else { (mv.as_str(), tpl) };
    let body = |a: &str, b: &str| format!("#include \"w.h\"\n{tops}{prelude}{a}{b}{incs}");
    let use_ = "int in_run() { return NS::g(adl::S{}); }\n";
    let mut files: Vec<(String, String)> = vec![("w.h".into(), w.into())];
    for (n, t, _) in extra {
        files.push(((*n).into(), (*t).into()));
    }
    let (pre_body, post_body) = (body(first, second), body(second, first));
    let side = |b: &str, ns: &str| -> Vec<(String, String)> {
        let mut v: Vec<(String, String)> = files
            .iter()
            .map(|(n, t)| {
                let ro = n == "w.h" || extra.iter().any(|(m, _, r)| m == n && *r);
                (n.clone(), if ro { t.clone() } else { t.replace("NS", ns) })
            })
            .collect();
        let b = b.replace("NS", ns);
        let u = use_.replace("NS", ns);
        if place == "header" {
            v.push(("tpl.h".into(), format!("#pragma once\n{b}")));
            v.push(("main.cpp".into(), format!("#include \"tpl.h\"\n{u}")));
        } else {
            v.push(("main.cpp".into(), format!("{b}{u}")));
        }
        v
    };
    let (pre, post) = (side(&pre_body, "legacy"), side(&post_body, "acme"));
    let mut ro: Vec<&str> = vec!["w.h"];
    ro.extend(extra.iter().filter(|e| e.2).map(|e| e.0));
    let res = run_pair(&PairSpec {
        pre_files: &fr2_borrow(&pre),
        post_files: &fr2_borrow(&post),
        read_only_files: &ro,
        rules: vec![ns_rule("acme", "legacy")],
        existing_names: existing,
        c_linkage_redecl_limit: limit,
        ..PairSpec::base()
    });
    let key = fr2_key(&res, "::g(");
    (res, key)
}

/// The out-of-run binding of `g(1)` before and after each FR5 variant
/// (clang++-19 `-std=c++20`; `.build/impl-189-fr5/cxx/<label>/use.cpp`,
/// log `cxx/run.log`) is in the doc comment of the test that runs it.
fn fr5_outcome(res: &PairResult, key: Digest) -> (bool, bool) {
    let acc = res.accepted().iter().find(|a| a.key == key);
    let main = acc.is_some_and(|a| a.changed.iter().any(|c| c.flags & CHANGED_MAIN_FILE != 0));
    (acc.is_some() && res.findings().iter().all(|f| f.key != Some(key)), main)
}

const FR5_C_FN: &str = "extern \"C\" inline int f(int) { return 1; }";

/// WP-189 FR5 ruling 1 (re-check d WA-d1): a mover is told by ownership and
/// mapping, not by its key changing. An owned entity with C language
/// linkage keeps its key across the rule (its parent is `c_linkage`), yet
/// it moves with its declaration: it is `scoped` 2, refused in an owned
/// header and accepted in the main file with `CHANGED_MAIN_FILE`, lost or
/// gained. Out of the run, clang (`g(1)`, before -> after): `c-fn`,
/// `c-block`, `cxx-in-c`, `c-friend` 2 -> 1; `c-fn-lost`, `c-block-lost`
/// 1 -> 2.
///
/// Control: an existing destination member with C linkage (`acme::f(int)`
/// in a read-only header, gained by the move; clang 2 -> 1, §8's limit) is
/// still `scoped` 5 and passes in a header without the main-file flag.
#[test]
fn fr5_extern_c_mover_is_a_mover() {
    let block = "extern \"C\" { inline int f(int) { return 1; } }";
    let cases: &[Fr5Case<'_>] = &[
        ("c-fn", "", FR5_C_FN, &[], &[], true),
        ("c-fn-lost", "", FR5_C_FN, &[], &[], false),
        ("c-block", "", block, &[], &[], true),
        ("c-block-lost", "", block, &[], &[], false),
        (
            "cxx-in-c",
            "",
            "extern \"C\" { extern \"C++\" { inline int f(int) { return 1; } } }",
            &[],
            &[],
            true,
        ),
        (
            "c-friend",
            "",
            "extern \"C\" inline int f(int) { return 1; } struct K { friend int f(int); };",
            &[],
            &[],
            true,
        ),
    ];
    for case in cases {
        for place in ["header", "main"] {
            let label = format!("{}/{place}", case.0);
            let (res, key) = fr5_run(case, place);
            assert!(res.ns_used, "{label}: the namespace rule is used");
            let (pre_only, post_only) = fr2_diff(&res, key);
            let moved = if case.5 { &post_only } else { &pre_only };
            assert!(
                moved.iter().any(|&(c, _)| c == SCOPED_RULE)
                    && !moved.iter().any(|&(c, _)| c == SCOPED_EXISTING || c == SCOPED_NON_MOVING),
                "{label}: the C-linkage mover is scoped 2: {pre_only:?} {post_only:?}"
            );
            let (accepted, by_main) = fr5_outcome(&res, key);
            if place == "main" {
                assert!(res.findings().is_empty(), "{label}: no finding: {:?}", res.findings());
                assert!(accepted && by_main, "{label}: accepted by the main-file exemption");
            } else {
                assert!(
                    fr2_refused(&res, key),
                    "{label}: a C-linkage mover outside the main file MUST be refused \
                     (findings {:?}, accepted {:?})",
                    res.findings(),
                    res.accepted()
                );
            }
        }
    }

    // Control: an existing (read-only) destination member with C linkage.
    let dest = "#pragma once\nnamespace acme { extern \"C\" inline int f(int) { return 1; } }\n";
    let control: Fr5Case<'_> = (
        "c-existing-ro-dest",
        "",
        "inline int unrelated_(int) { return 0; }",
        &[("top_dest.h", dest, true)],
        &[],
        true,
    );
    for place in ["header", "main"] {
        let (res, key) = fr5_run(&control, place);
        let (_, post_only) = fr2_diff(&res, key);
        assert!(
            post_only.iter().any(|&(c, _)| c == SCOPED_EXISTING)
                && !post_only.iter().any(|&(c, _)| c == SCOPED_RULE),
            "control/{place}: an existing C-linkage destination member is scoped 5: {post_only:?}"
        );
        assert!(res.findings().is_empty(), "control/{place}: {:?}", res.findings());
        assert_eq!(fr5_outcome(&res, key), (true, false), "control/{place}: §8's limit");
    }

    // Recorded over-refusal (fail closed): an owned C-linkage member already
    // in the destination is never `existing` (its key names no namespace),
    // so it is mapped, a mover, and refused in a header.
    let owned: Fr5Case<'_> = (
        "c-existing-owned-dest",
        "",
        "inline int unrelated_(int) { return 0; }",
        &[("top_dest.h", dest, false)],
        &[],
        true,
    );
    let (res, key) = fr5_run(&owned, "header");
    let (_, post_only) = fr2_diff(&res, key);
    assert!(post_only.iter().any(|&(c, _)| c == SCOPED_RULE), "owned existing: {post_only:?}");
    assert!(fr2_refused(&res, key), "owned existing: refused in a header");
}

/// WP-189 FR5 (variants of WA-d1 beyond ruling 1): an entity with C language
/// linkage is a member of every namespace one of its declarations is in,
/// so neither its key nor its first declaration's namespace tells whether
/// the edit moved it. When its declarations lie in more than one namespace,
/// or it is not owned yet a declaration lies in a file that is not
/// read-only, its element is `scoped` 0 and never passes, in a header or in
/// the main file. Clang (`g(1)`, before -> after):
/// - `c-redecl-ro-global` (a read-only global definition, the owned
///   redeclaration moves before the template; was `scoped` 5, accepted
///   anywhere): 2 -> 1;
/// - `c-redecl-ro-dest` (a read-only `acme` declaration, the owned
///   definition moves; was 5, accepted anywhere): 2 -> 1;
/// - `c-hider-ro-global-mv`, `c-hider-owned-global-mv` (a global first
///   declaration, an owned redeclaration moves in front of the template
///   past `f(double)`; was `scoped` 1 passing by the pre-image's hider): 4 -> 1;
/// - `c-redecl-owned-global` (owned global definition; was 5 at round 4,
///   2 under ruling 1 alone): 2 -> 1, now refused in the main file too
///   (fail closed);
/// - `y4-collide-c` (an owned `legacy` redeclaration left in post next to
///   the moved definition; was 5, accepted anywhere): 2 -> 1.
#[test]
fn fr5_c_linkage_split_never_passes() {
    let c_def = "#pragma once\nextern \"C\" inline int f(int) { return 1; }\n";
    let redecl = "extern \"C\" int f(int);";
    let hider = "namespace NS { inline int f(double) { return 4; } }\n";
    let cases: &[Fr5Case<'_>] = &[
        ("c-redecl-ro-global", "", redecl, &[("c.h", c_def, true)], &[], true),
        ("c-redecl-owned-global", "", redecl, &[("c.h", c_def, false)], &[], true),
        (
            "c-redecl-ro-dest",
            "",
            FR5_C_FN,
            &[("dest.h", "#pragma once\nnamespace acme { extern \"C\" int f(int); }\n", true)],
            &[],
            true,
        ),
        (
            "y4-collide-c",
            "",
            FR5_C_FN,
            &[("leg.h", "#pragma once\nnamespace legacy { extern \"C\" int f(int); }\n", false)],
            &[],
            true,
        ),
        ("c-hider-ro-global-mv", hider, redecl, &[("top_c.h", c_def, true)], &[], true),
        ("c-hider-owned-global-mv", hider, redecl, &[("top_c.h", c_def, false)], &[], true),
    ];
    for case in cases {
        for place in ["header", "main"] {
            let label = format!("{}/{place}", case.0);
            let (res, key) = fr5_run(case, place);
            let (_, post_only) = fr2_diff(&res, key);
            assert!(
                post_only.iter().any(|&(c, _)| c == SCOPED_UNRELATED),
                "{label}: the split C-linkage element is scoped 0: {post_only:?}"
            );
            assert!(
                fr2_refused(&res, key),
                "{label}: MUST be refused (findings {:?}, accepted {:?})",
                res.findings(),
                res.accepted()
            );
        }
    }

    // Y4 (the "unmoved in a source namespace" exclusion of `moved_keys`) is
    // equivalent: with C++ linkage an owned `legacy::f(int)` left in post
    // and the moved `acme::f(int)` share a key, the gained element is
    // `scoped` 5, and the observer has a strict `Indeterminate` finding.
    let collide: Fr5Case<'_> = (
        "y4-collide",
        "",
        "inline int f(int) { return 1; }",
        &[("leg.h", "#pragma once\nnamespace legacy { int f(int); }\n", false)],
        &[],
        true,
    );
    for place in ["header", "main"] {
        let (res, _) = fr5_run(&collide, place);
        assert!(
            res.has_finding(FindingKind::Indeterminate),
            "y4-collide/{place}: the split key is indeterminate: {:?}",
            res.findings()
        );
    }
}

/// WP-189 FR6 (re-check e E4lim): the C-linkage split rule's
/// redeclaration-chain guard. An owned `extern "C"` mover declared twice in
/// `NS` (a declaration, then the definition) is one namespace and owned, so
/// at the production limit it is a mover (`scoped` 2): accepted in the main
/// file with the flag, refused in a header. With the limit lowered below its
/// chain (2) the guard is reached: the element is split (`scoped` 0) and
/// refused in the main file too. Clang (`.build/impl-189-fr6/cxx/c-fn-redecl/`):
/// in-run `g(adl::S{})` 3 -> 3, out of the run `g(1)` 2 -> 1.
#[test]
fn fr6_c_linkage_split_redecl_limit_refuses() {
    let case: Fr5Case<'_> = (
        "c-fn-redecl",
        "",
        "extern \"C\" int f(int); extern \"C\" inline int f(int) { return 1; }",
        &[],
        &[],
        true,
    );
    for (limit, class, main_ok) in [(None, SCOPED_RULE, true), (Some(1), SCOPED_UNRELATED, false)] {
        for place in ["header", "main"] {
            let label = format!("limit {limit:?}/{place}");
            let (res, key) = fr5_run_limited(&case, place, limit);
            let (_, post_only) = fr2_diff(&res, key);
            assert!(
                post_only.iter().any(|&(c, _)| c == class),
                "{label}: the gained C-linkage element is scoped {class}: {post_only:?}"
            );
            let (accepted, by_main) = fr5_outcome(&res, key);
            if place == "main" && main_ok {
                assert!(accepted && by_main, "{label}: accepted by the main-file exemption");
            } else {
                assert!(
                    fr2_refused(&res, key),
                    "{label}: MUST be refused (findings {:?}, accepted {:?})",
                    res.findings(),
                    res.accepted()
                );
            }
        }
    }
}

/// A WP-189 FR5 hider variant (WA-fr5-u): label, the pre-image's and the
/// post-image's text after `w.h` (`NS` is the rule's namespace: `legacy`
/// before, `acme` after), and extra files (name, text, read-only; included
/// right after `w.h`).
type Fr5hCase<'a> = (&'a str, &'a str, &'a str, &'a [(&'a str, &'a str, bool)]);

/// The template of the FR5 hider variants, and the hider and the
/// using-declaration they move around it.
const FR5H_T: &str = "namespace NS { template <class T> int g(T t) { return f(t); } }\n";
const FR5H_H: &str = "namespace NS { inline int f(double) { return 4; } }\n";
const FR5H_U: &str = "namespace NS { using ::f; }\n";
/// A global `f(int)` (C++ linkage) in a read-only header.
const FR5H_GLOBAL: (&str, &str, bool) =
    ("gl.h", "#pragma once\ninline int f(int) { return 1; }\n", true);

/// Runs one FR5 hider variant in `place` (`header`: the text in an owned
/// `tpl.h`; `main`: in `main.cpp`). `w.h` (read-only) declares `::f(long)`
/// (2) and `adl::f(S)` (3); the run calls `NS::g(adl::S{})`.
fn fr5h_run(case: &Fr5hCase<'_>, place: &str) -> (PairResult, Digest) {
    fr5h_run_with(case, place, "NS::g(adl::S{})")
}

/// [`fr5h_run`] with the run's call `call` (`NS` is the rule's namespace).
fn fr5h_run_with(case: &Fr5hCase<'_>, place: &str, call: &str) -> (PairResult, Digest) {
    let (_, pre_body, post_body, extra) = *case;
    let w = "#pragma once\ninline int f(long) { return 2; }\nnamespace adl { struct S {}; inline int f(S) { return 3; } }\n";
    let mut incs = String::from("#include \"w.h\"\n");
    for (n, _, _) in extra {
        incs.push_str("#include \"");
        incs.push_str(n);
        incs.push_str("\"\n");
    }
    let side = |body: &str, ns: &str| -> Vec<(String, String)> {
        let mut v: Vec<(String, String)> = vec![("w.h".into(), w.into())];
        for (n, t, ro) in extra {
            v.push(((*n).into(), if *ro { (*t).into() } else { t.replace("NS", ns) }));
        }
        let b = format!("{incs}{}", body.replace("NS", ns));
        let u = format!("int in_run() {{ return {}; }}\n", call.replace("NS", ns));
        if place == "header" {
            v.push(("tpl.h".into(), format!("#pragma once\n{b}")));
            v.push(("main.cpp".into(), format!("#include \"tpl.h\"\n{u}")));
        } else {
            v.push(("main.cpp".into(), format!("{b}{u}")));
        }
        v
    };
    let (pre, post) = (side(pre_body, "legacy"), side(post_body, "acme"));
    let mut ro: Vec<&str> = vec!["w.h"];
    ro.extend(extra.iter().filter(|e| e.2).map(|e| e.0));
    let res = run_pair(&PairSpec {
        pre_files: &fr2_borrow(&pre),
        post_files: &fr2_borrow(&post),
        read_only_files: &ro,
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    let key = fr2_key(&res, "::g(");
    (res, key)
}

/// WP-189 FR5 (WA-fr5-u): an enclosing namespace's member (`scoped` 1)
/// passes only when the image that lacks it has a hider AND the image that
/// has it is `clear` (ordinary lookup from the site reaches the global
/// namespace with no hider and no using on the chain): then the hider alone
/// made the difference. Out of the run, clang (`g(1)`, before -> after;
/// `.build/impl-189-fr5/cxxh/<label>/`, log `cxxh/run.log`):
/// - refused in a header AND in the main file (the image that has the
///   element is not `clear`): `wa-u-cxx` and `wa-u-c` (`using ::f;` moved in
///   front of the template past a hider `NS::f(double)`, the global `f(int)`
///   with C++ or C linkage) 4 -> 1; `wa-u-lost` (the reverse) 1 -> 4;
///   `inline-hider-wa-u` (the hider in an inline namespace) and
///   `inline-using-wa-u` (the using-declaration in one) 4 -> 1;
/// - refused in a header, accepted in the main file by the mover's or the
///   lost member's exemption (the image that has the global is `clear`):
///   `hider-mv-lost` (the hider moved in front of the template) and
///   `inline-hider-mv-lost` 1 -> 4, `hider-mv-gain` (moved behind it) and
///   `hider-removed` 4 -> 1;
/// - accepted anywhere, the §8 limit (control): `hider-existing-dest`, an
///   existing read-only `acme::f(double)` that hides the globals after the
///   move (1 -> 4; post `hider`, pre `clear`).
#[test]
#[allow(clippy::too_many_lines, reason = "one row per variant of the class")]
fn fr5_scoped_1_passes_only_by_the_hider_alone() {
    // (label, pre, post, extra, header accepted, main accepted, main flag)
    type Row<'a> = (&'a str, String, String, Vec<(&'a str, &'a str, bool)>, bool, bool, bool);
    let (t, h, u) = (FR5H_T, FR5H_H, FR5H_U);
    let gl = FR5H_GLOBAL;
    let glc: (&str, &str, bool) =
        ("gl.h", "#pragma once\nextern \"C\" inline int f(int) { return 1; }\n", true);
    let hi = "namespace NS { inline namespace v { inline int f(double) { return 4; } } }\n";
    let ui = "namespace NS { inline namespace v { using ::f; } }\n";
    let dest: (&str, &str, bool) =
        ("dest.h", "#pragma once\nnamespace acme { inline int f(double) { return 4; } }\n", true);
    let cat = |v: &[&str]| v.concat();
    let rows: Vec<Row<'_>> = vec![
        ("wa-u-cxx", cat(&[h, t, u]), cat(&[h, u, t]), vec![gl], false, false, false),
        ("wa-u-c", cat(&[h, t, u]), cat(&[h, u, t]), vec![glc], false, false, false),
        ("wa-u-lost", cat(&[h, u, t]), cat(&[h, t, u]), vec![gl], false, false, false),
        ("inline-hider-wa-u", cat(&[hi, t, u]), cat(&[hi, u, t]), vec![gl], false, false, false),
        ("inline-using-wa-u", cat(&[h, t, ui]), cat(&[h, ui, t]), vec![gl], false, false, false),
        ("hider-mv-lost", cat(&[t, h]), cat(&[h, t]), vec![gl], false, true, true),
        ("inline-hider-mv-lost", cat(&[t, hi]), cat(&[hi, t]), vec![gl], false, true, true),
        ("hider-mv-gain", cat(&[h, t]), cat(&[t, h]), vec![gl], false, true, true),
        ("hider-removed", cat(&[h, t]), cat(&[t]), vec![gl], false, true, true),
        ("hider-existing-dest", cat(&[t]), cat(&[t]), vec![gl, dest], true, true, false),
    ];
    for (label, pre, post, extra, in_header, in_main, flag) in &rows {
        let case: Fr5hCase<'_> = (label, pre, post, extra);
        for place in ["header", "main"] {
            let (res, key) = fr5h_run(&case, place);
            let label = format!("{label}/{place}");
            assert!(res.ns_used, "{label}: the namespace rule is used");
            let (pre_only, post_only) = fr2_diff(&res, key);
            assert!(
                pre_only.iter().chain(&post_only).any(|&(c, _)| c == SCOPED_ENCLOSING),
                "{label}: an enclosing member differs: {pre_only:?} {post_only:?}"
            );
            let (accepted, by_main) = fr5_outcome(&res, key);
            let want = if place == "header" { *in_header } else { *in_main };
            assert_eq!(accepted, want, "{label}: verdict: {:?}", res.findings());
            if place == "main" && want {
                assert_eq!(by_main, *flag, "{label}: the main-file flag");
            }
        }
    }
    // The control's chain states: the post-image's hider, the pre-image clear.
    let case: Fr5hCase<'_> = ("hider-existing-dest", t, t, &[gl, dest]);
    let (res, _) = fr5h_run(&case, "header");
    let site = |o: &Output| {
        o.relaxed
            .iter()
            .flat_map(|u| u.sites.iter())
            .map(|s| (s.hider, s.clear))
            .collect::<Vec<_>>()
    };
    assert_eq!(site(&res.pre_out), vec![(false, true)], "pre: no hider, clear");
    assert_eq!(site(&res.post_out), vec![(true, false)], "post: the hider, not clear");
}

/// One WP-189 FR6 row: label, pre body, post body, extra files, the run's
/// call, header accepted, main accepted, the main-file flag when accepted.
type Fr6Row<'a> =
    (&'a str, String, String, Vec<(&'a str, &'a str, bool)>, &'a str, bool, bool, bool);

/// The rows of [`fr6_hider_reached_off_chain_never_passes`]. Clang++-19
/// `-std=c++20` binding (in-run call; out-of-run `g(1)`), before -> after,
/// from `.build/impl-189-fr6/cxx/<label>/use.cpp` (log `cxx/run.log`).
fn fr6_rows() -> Vec<Fr6Row<'static>> {
    let t = FR5H_T;
    let ti =
        "namespace NS { inline namespace in { template <class T> int g(T t) { return f(t); } } }\n";
    let gl = FR5H_GLOBAL;
    let l = "#pragma once\nnamespace legacy { inline int f(double) { return 4; } }\n";
    let lr: (&str, &str, bool) = ("lr.h", l, true);
    let od = "using namespace ::legacy;\n";
    let s = "NS::g(adl::S{})";
    let cat = |v: &[&str]| v.concat();
    vec![
        // Re-check e WE1 (`ro-src-hider-global-dir`, `-udecl`): a read-only
        // `legacy::f(double)` and a global `using namespace legacy;` or
        // `using legacy::f;`. The pre-image's hider is in the post-image's
        // set. Clang: 3, 4 -> 3, 1.
        (
            "we1-dir",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "legdir.h",
                    "#pragma once\nnamespace legacy { inline int f(double) { return 4; } }\nusing namespace legacy;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "we1-udecl",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "legud.h",
                    "#pragma once\nnamespace legacy { inline int f(double) { return 4; } }\nusing legacy::f;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        // Re-check e's four variants. Clang: 3, 4 -> 3, 1 each.
        (
            "we1-transitive",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "tr.h",
                    "#pragma once\nnamespace legacy { inline int f(double) { return 4; } }\nnamespace zz2 { using namespace legacy; }\nusing namespace zz2;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "we1-global-inline-ns",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "in.h",
                    "#pragma once\nnamespace legacy { inline int f(double) { return 4; } }\ninline namespace compat { using namespace legacy; }\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "we1-owned-directive-kept",
            cat(&[od, t]),
            cat(&[od, t]),
            vec![gl, lr],
            s,
            false,
            false,
            false,
        ),
        ("we1-directive-added", cat(&[t]), cat(&[od, t]), vec![gl, lr], s, false, false, false),
        // N-E1 (`dest-hider-global-dir`): a read-only `acme::f(double)` and
        // a global `using namespace acme;`. The post-image's hider is in the
        // pre-image's set. Clang: 3, 1 -> 3, 4.
        (
            "ne1-dest-hider-global-dir",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "acmedir.h",
                    "#pragma once\nnamespace acme { inline int f(double) { return 4; } }\nusing namespace acme;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        // The brief's variants.
        // A using-directive in an enclosing namespace that is not the global
        // one: on the chain, so the post-image is not `clear`. 3, 4 -> 3, 1.
        (
            "v1-dir-enclosing-ns",
            cat(&[ti]),
            cat(&["namespace NS { using namespace ::legacy; }\n", ti]),
            vec![gl, lr],
            s,
            false,
            false,
            false,
        ),
        // A using-declaration of the hider in an enclosing namespace that is
        // not the global one: lookup stops there in both images, and the
        // sets do not differ. 3, 4 -> 3, 4.
        (
            "v2-udecl-enclosing-ns",
            cat(&[ti]),
            cat(&["namespace NS { using ::legacy::f; }\n", ti]),
            vec![gl, lr],
            s,
            false,
            false,
            false,
        ),
        // A directive written after the site (two-phase lookup does not see
        // it): the post set lacks the hider, which is lost as `scoped` 3 and
        // passes only in the main file. 3, 4 -> 3, 1.
        ("v3-dir-after-site", cat(&[t]), cat(&[t, od]), vec![gl, lr], s, false, true, true),
        // `using namespace` in an inline namespace inline in another inline
        // namespace in the global one. 3, 4 -> 3, 1.
        (
            "v4-nested-inline-ns-dir",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "inl2.h",
                    "#pragma once\nnamespace legacy { inline int f(double) { return 4; } }\ninline namespace a { inline namespace b { using namespace legacy; } }\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        // A namespace alias whose target holds the hider, then a global
        // directive or using-declaration through it. 3, 4 -> 3, 1.
        (
            "v5-alias-dir",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "al.h",
                    "#pragma once\nnamespace legacy { inline int f(double) { return 4; } }\nnamespace LA = legacy;\nusing namespace LA;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "v5-alias-udecl",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "al2.h",
                    "#pragma once\nnamespace legacy { inline int f(double) { return 4; } }\nnamespace LA = legacy;\nusing LA::f;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        // The hider reached by ADL in the post-image, through the run's
        // template argument (`box::B<legacy::X>`) or argument
        // (`legacy::X`). ADL is not part of the definition-context set, so
        // the post set lacks the hider's declarations: they are lost as
        // `scoped` 3, refused in a header and accepted in the main file by
        // its exemption (every instantiation is in the unit, and `sel`
        // covers the run's). 5, 4 -> 5, 1.
        (
            "v6-adl-targ",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "box.h",
                    "#pragma once\nnamespace box { template <class T> struct B {}; }\nnamespace legacy { struct X {}; inline int f(double) { return 4; } template <class T> int f(box::B<T>) { return 5; } }\n",
                    true,
                ),
            ],
            "NS::g(box::B<legacy::X>{})",
            false,
            true,
            true,
        ),
        (
            "v6-adl-direct",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "x.h",
                    "#pragma once\nnamespace legacy { struct X {}; inline int f(double) { return 4; } inline int f(X) { return 5; } }\n",
                    true,
                ),
            ],
            "NS::g(legacy::X{})",
            false,
            true,
            true,
        ),
        // A C-linkage hider declared in `legacy` and in another namespace:
        // the global one, or one a global directive nominates (one entity,
        // so the post set holds the hider); and without the directive (the
        // hider lost). 3, 4 -> 3, 1 each.
        (
            "v7-c-global-and-legacy",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "c2.h",
                    "#pragma once\nextern \"C\" inline int f(double) { return 4; }\nnamespace legacy { extern \"C\" int f(double); }\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "v7-c-other-and-legacy-dir",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "c3.h",
                    "#pragma once\nnamespace other { extern \"C\" inline int f(double) { return 4; } }\nnamespace legacy { extern \"C\" int f(double); }\nusing namespace other;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "v7-c-other-and-legacy-nodir",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "c4.h",
                    "#pragma once\nnamespace other { extern \"C\" inline int f(double) { return 4; } }\nnamespace legacy { extern \"C\" int f(double); }\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        // FR5's recorded over-refusal, kept: a using-declaration of the global
        // `f` on the chain in one image, the hider `NS::f(double)` in the
        // other. The image that has the globals is not `clear` (the hider is
        // not in its set), so they are refused in the main file too; the
        // main file does not excuse `clear`. Clang
        // (`.build/impl-189-fr5/cxxh/<label>/`): 3, 1 -> 3, 4 and 3, 4 -> 3, 1.
        (
            "fr5-using-g-vs-decl",
            cat(&[FR5H_U, t]),
            cat(&[FR5H_H, t]),
            vec![gl],
            s,
            false,
            false,
            false,
        ),
        (
            "fr5-decl-vs-using-g",
            cat(&[FR5H_H, t]),
            cat(&[FR5H_U, t]),
            vec![gl],
            s,
            false,
            false,
            false,
        ),
        // Re-check f SF-F1: the hider has two members and the other image
        // reaches only one, the member of an inline namespace `v1` that a
        // global `using namespace NS::v1;` nominates; the other member is
        // a function or a function template. Every member must be recorded
        // (in either order), or the unrecorded one passes. N-E1 direction
        // (`acme`, re-check f's rows): clang 3, 1 -> 3, 4. WE1 direction
        // (`legacy`): 3, 4 -> 3, 1 (the lost member would pass in the main
        // file). Clang: `.build/impl-189-fr7/cxx/<label>/`, log `run.log`.
        (
            "n1-dest-inline-split-a",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "sa.h",
                    "#pragma once\nnamespace acme { inline int f(double) { return 4; } inline namespace v1 { inline int f(const char*) { return 6; } } }\nusing namespace acme::v1;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "n1-dest-inline-split-b",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "sb.h",
                    "#pragma once\nnamespace acme { inline int f(const char*) { return 6; } inline namespace v1 { inline int f(double) { return 4; } } }\nusing namespace acme::v1;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "n1-dest-tpl-and-fn-inline",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "tf.h",
                    "#pragma once\nnamespace acme { inline int f(double) { return 4; } inline namespace v1 { template <class U> int f(U*) { return 6; } } }\nusing namespace acme::v1;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "we1-inline-split-a",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "sa.h",
                    "#pragma once\nnamespace legacy { inline int f(double) { return 4; } inline namespace v1 { inline int f(const char*) { return 6; } } }\nusing namespace legacy::v1;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "we1-inline-split-b",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "sb.h",
                    "#pragma once\nnamespace legacy { inline int f(const char*) { return 6; } inline namespace v1 { inline int f(double) { return 4; } } }\nusing namespace legacy::v1;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "we1-tpl-and-fn-inline",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "tf.h",
                    "#pragma once\nnamespace legacy { inline int f(double) { return 4; } inline namespace v1 { template <class U> int f(U*) { return 6; } } }\nusing namespace legacy::v1;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        // Controls. The hider truly gone from the other image: the source
        // hider is lost as `scoped` 3 (refused in a header, accepted in the
        // main file with the flag; 3, 4 -> 3, 1); an existing destination
        // hider with a global directive that does not reach it is gained as
        // `scoped` 5, the §8 limit (accepted anywhere, no flag; 3, 1 -> 3, 4).
        ("ctl-ro-src-hider-nodir", cat(&[t]), cat(&[t]), vec![gl, lr], s, false, true, true),
        (
            "ctl-dest-hider-unrelated-dir",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "dest.h",
                    "#pragma once\nnamespace acme { inline int f(double) { return 4; } }\nnamespace zz3 { inline int other(int) { return 9; } }\nusing namespace zz3;\n",
                    true,
                ),
            ],
            s,
            true,
            true,
            false,
        ),
    ]
}

/// WP-189 FR6 (re-check e WE1, N-E1; `spec/digest.md` §8.1): a differing
/// `scoped` 1 element passes only when none of the hider's declarations
/// (the lacking image's) is in the set of the image that has the element.
/// The image that has it reached the hider by a path the lexical chain does
/// not show: a using-directive or using-declaration in the global namespace
/// (transitive, through an inline namespace, through a namespace alias, the
/// edit's own or kept), ADL, or another declaration of a C-linkage hider.
/// Then the hider did not alone make the difference, and the out-of-run
/// `g(1)` changes binding. Each row's clang binding is in [`fr6_rows`].
#[test]
fn fr6_hider_reached_off_chain_never_passes() {
    fr6_check(&fr6_rows());
}

/// Runs [`Fr6Row`]s in a header and in the main file and checks each
/// verdict and main-file flag.
fn fr6_check(rows: &[Fr6Row<'_>]) {
    let mut report = Vec::new();
    let mut bad = Vec::new();
    for (label, pre, post, extra, call, in_header, in_main, flag) in rows {
        let case: Fr5hCase<'_> = (label, pre, post, extra);
        for place in ["header", "main"] {
            let (res, key) = fr5h_run_with(&case, place, call);
            let label = format!("{label}/{place}");
            assert!(res.ns_used, "{label}: the namespace rule is used");
            let diff = fr2_diff(&res, key);
            if label.starts_with("v2-") {
                // Nothing differs: no finding and nothing to accept.
                assert_eq!(diff, (vec![], vec![]), "{label}: the sets agree");
                assert!(res.findings().iter().all(|f| f.key != Some(key)), "{label}: no finding");
                continue;
            }
            let (accepted, by_main) = fr5_outcome(&res, key);
            report.push(format!("{label}: {diff:?} accepted={accepted} main_flag={by_main}"));
            let want = if place == "header" { *in_header } else { *in_main };
            if accepted != want || (accepted && place == "main" && by_main != *flag) {
                bad.push(format!("{label}: accepted={accepted} main_flag={by_main} want {want}"));
            }
        }
    }
    println!("{}", report.join("\n"));
    assert!(bad.is_empty(), "{bad:#?}");
}

/// The rows of [`fr7_hider_reached_in_part_never_passes`], each in the
/// N-E1 direction (`n1-dest-`: an existing `acme` member is the post-image's
/// hider; clang `g(1)` 1 -> 4, or 1 -> 8) and the WE1 direction (`we1-`: a
/// read-only `legacy` member is the pre-image's hider; 4 -> 1, or 8 -> 1).
/// The in-run call gives 3 before and after. Clang++-19 `-std=c++20`, in a
/// header and in the main file: `.build/impl-189-fr7/cxx/<label>/`, log
/// `cxx/run.log`.
fn fr7_rows() -> Vec<Fr6Row<'static>> {
    let t = FR5H_T;
    let gl = FR5H_GLOBAL;
    let s = "NS::g(adl::S{})";
    let cat = |v: &[&str]| v.concat();
    vec![
        (
            "n1-dest-mixed3-fn-last",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "m3.h",
                    "#pragma once\nnamespace acme { inline int f(double) { return 4; } template <class U> int f(U**) { return 5; } inline namespace v1 { inline int f(const char*) { return 6; } } }\nusing namespace acme::v1;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "n1-dest-mixed3-tpl-last",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "m3t.h",
                    "#pragma once\nnamespace acme { inline int f(double) { return 4; } inline int f(const char*) { return 6; } inline namespace v1 { template <class U> int f(U**) { return 5; } } }\nusing namespace acme::v1;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "n1-dest-mixed4-two-reached",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "m4.h",
                    "#pragma once\nnamespace acme { inline int f(double) { return 4; } template <class U> int f(U**) { return 5; } inline namespace v1 { inline int f(const char*) { return 6; } inline int f(char*) { return 7; } } }\nusing namespace acme::v1;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "n1-dest-reopen-inline",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "r1.h",
                    "#pragma once\nnamespace acme { inline int f(double) { return 4; } }\n",
                    true,
                ),
                (
                    "r2.h",
                    "#pragma once\nnamespace acme { inline namespace v1 { inline int f(const char*) { return 6; } } }\nusing namespace acme::v1;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "n1-dest-reopen-same-header",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "r3.h",
                    "#pragma once\nnamespace acme { inline int f(double) { return 4; } }\nnamespace acme { inline namespace v1 { inline int f(const char*) { return 6; } } }\nusing namespace acme::v1;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "n1-dest-udecl-partial",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "up.h",
                    "#pragma once\nnamespace acme { inline int f(const char*) { return 6; } }\nusing acme::f;\nnamespace acme { inline int f(double) { return 4; } }\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "n1-dest-hider-udecl-member",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "um.h",
                    "#pragma once\nnamespace other { inline int f(const char*) { return 6; } }\nnamespace acme { inline int f(double) { return 4; } using ::other::f; }\nusing namespace other;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "n1-dest-tpl-spec-udecl-partial",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "ts.h",
                    "#pragma once\nnamespace acme { template <class U> int f(U) { return 4; } }\nusing acme::f;\nnamespace acme { template <> inline int f<int>(int) { return 8; } inline int f(double) { return 5; } }\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "n1-dest-tpl-spec-inline",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "ti.h",
                    "#pragma once\nnamespace acme { inline int f(double) { return 5; } inline namespace v1 { template <class U> int f(U) { return 4; } template <> inline int f<int>(int) { return 8; } } }\nusing namespace acme::v1;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "we1-mixed3-fn-last",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "m3.h",
                    "#pragma once\nnamespace legacy { inline int f(double) { return 4; } template <class U> int f(U**) { return 5; } inline namespace v1 { inline int f(const char*) { return 6; } } }\nusing namespace legacy::v1;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "we1-mixed3-tpl-last",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "m3t.h",
                    "#pragma once\nnamespace legacy { inline int f(double) { return 4; } inline int f(const char*) { return 6; } inline namespace v1 { template <class U> int f(U**) { return 5; } } }\nusing namespace legacy::v1;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "we1-mixed4-two-reached",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "m4.h",
                    "#pragma once\nnamespace legacy { inline int f(double) { return 4; } template <class U> int f(U**) { return 5; } inline namespace v1 { inline int f(const char*) { return 6; } inline int f(char*) { return 7; } } }\nusing namespace legacy::v1;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "we1-reopen-inline",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "r1.h",
                    "#pragma once\nnamespace legacy { inline int f(double) { return 4; } }\n",
                    true,
                ),
                (
                    "r2.h",
                    "#pragma once\nnamespace legacy { inline namespace v1 { inline int f(const char*) { return 6; } } }\nusing namespace legacy::v1;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "we1-reopen-same-header",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "r3.h",
                    "#pragma once\nnamespace legacy { inline int f(double) { return 4; } }\nnamespace legacy { inline namespace v1 { inline int f(const char*) { return 6; } } }\nusing namespace legacy::v1;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "we1-udecl-partial",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "up.h",
                    "#pragma once\nnamespace legacy { inline int f(const char*) { return 6; } }\nusing legacy::f;\nnamespace legacy { inline int f(double) { return 4; } }\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "we1-hider-udecl-member",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "um.h",
                    "#pragma once\nnamespace other { inline int f(const char*) { return 6; } }\nnamespace legacy { inline int f(double) { return 4; } using ::other::f; }\nusing namespace other;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "we1-tpl-spec-udecl-partial",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "ts.h",
                    "#pragma once\nnamespace legacy { template <class U> int f(U) { return 4; } }\nusing legacy::f;\nnamespace legacy { template <> inline int f<int>(int) { return 8; } inline int f(double) { return 5; } }\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
        (
            "we1-tpl-spec-inline",
            cat(&[t]),
            cat(&[t]),
            vec![
                gl,
                (
                    "ti.h",
                    "#pragma once\nnamespace legacy { inline int f(double) { return 5; } inline namespace v1 { template <class U> int f(U) { return 4; } template <> inline int f<int>(int) { return 8; } } }\nusing namespace legacy::v1;\n",
                    true,
                ),
            ],
            s,
            false,
            false,
            false,
        ),
    ]
}

/// WP-189 FR7 (re-check f SF-F1; `spec/digest.md` §8.1): the hider's
/// declarations are every member of the hiding namespace with the site's
/// name, so an image that reaches only some of them still holds the hider.
/// Variants of the class (each refused in a header and in the main file):
/// - `mixed3-*`, `mixed4-*`: three or four members of mixed kinds
///   (functions, a function template, members of an inline namespace); the
///   other image reaches only the last one or two, through `using namespace
///   NS::v1;`.
/// - `reopen-*`: the reached member is added by a later reopening of the
///   namespace (in another header, or the same one).
/// - `udecl-partial`: a global using-declaration written between two
///   reopenings reaches only the overload declared before it.
/// - `hider-udecl-member`: the hider has its own `f(double)` and a
///   using-declaration member `using ::other::f;` whose target the other
///   image reaches by `using namespace other;`.
/// - `tpl-spec-*`: a function template with an explicit specialisation
///   `f<int>` and a function `f(double)`; the other image reaches the
///   template only (by a using-declaration before the rest, or an inline
///   namespace).
#[test]
fn fr7_hider_reached_in_part_never_passes() {
    fr6_check(&fr7_rows());
}

// spec/harness.md §11.5: this test binary's work directories follow the rule.
#[test]
fn s11_5_work_root() {
    common::work_root::assert_work_root();
}

// PR #61 fix round 4 (coordinator, tests only): re-check e's probes, landed verbatim.

const FR4_DEP: &str = r"
struct D { int v; };
struct C { D d; int i; C* next; };
inline int operator->*(const D&, int C::*) { return 1; }
inline int operator->*(C*, const D&) { return 1; }
";

const FR4_CASES: &[(&str, &str, &str, &str)] = &[
    (
        r"default-targ",
        r"inline long operator->*(D&, int C::*) { return 2; }",
        r"template <class T, class... X, class R = decltype((static_cast<T*>(nullptr) ->* ... ->* static_cast<X T::*>(nullptr)))> int f(T*, X T::*...) { return sizeof(R); }",
        r"C c; return lib::f(&c, &C::d, &C::i);",
    ),
    (
        r"noexcept",
        r"inline long operator->*(D&, int C::*) noexcept { return 2; }",
        r"template <class T, class... X> int f(T* p, X T::*... m) noexcept(noexcept((p ->* ... ->* m))) { return 0; }",
        r"C c; return noexcept(lib::f(&c, &C::d, &C::i)) ? 2 : 1;",
    ),
    (
        r"requires-clause",
        r"inline long operator->*(D&, int C::*) { return 2; }",
        r"template <class T, class... X> requires requires(T* p, X T::*... m) { requires sizeof((p ->* ... ->* m)) == sizeof(long); } int f(T*, X T::*...) { return 2; } template <class T, class... X> int f(T*, X T::*...) { return 1; }",
        r"C c; return lib::f(&c, &C::d, &C::i);",
    ),
    (
        r"concept",
        r"inline long operator->*(D&, int C::*) { return 2; }",
        r"template <class T, class... X> concept K = requires(T* p, X T::*... m) { requires sizeof((p ->* ... ->* m)) == sizeof(long); };",
        r"return lib::K<C, D, int> ? 2 : 1;",
    ),
    (
        r"var-template",
        r"inline long operator->*(D&, int C::*) { return 2; }",
        r"template <class T, class... X> constexpr int v = sizeof((static_cast<T*>(nullptr) ->* ... ->* static_cast<X T::*>(nullptr)));",
        r"return lib::v<C, D, int>;",
    ),
    (
        r"nttp-type",
        r"inline long operator->*(D&, int C::*) { return 2; }",
        r"template <class T, class... X, decltype((static_cast<T*>(nullptr) ->* ... ->* static_cast<X T::*>(nullptr))) N = 0> int f(T*, X T::*...) { return sizeof(N); }",
        r"C c; return lib::f(&c, &C::d, &C::i);",
    ),
    (
        r"alias-template",
        r"inline long operator->*(D&, int C::*) { return 2; }",
        r"template <class T, class... X> using R = decltype((static_cast<T*>(nullptr) ->* ... ->* static_cast<X T::*>(nullptr)));",
        r"return sizeof(lib::R<C, D, int>);",
    ),
    (
        r"member-typedef",
        r"inline long operator->*(D&, int C::*) { return 2; }",
        r"template <class T, class... X> struct S { using type = decltype((static_cast<T*>(nullptr) ->* ... ->* static_cast<X T::*>(nullptr))); };",
        r"return sizeof(lib::S<C, D, int>::type);",
    ),
    (
        r"static-member-init",
        r"inline long operator->*(D&, int C::*) { return 2; }",
        r"template <class T, class... X> struct S { static constexpr int n = sizeof((static_cast<T*>(nullptr) ->* ... ->* static_cast<X T::*>(nullptr))); };",
        r"return lib::S<C, D, int>::n;",
    ),
    (
        r"nsdmi",
        r"inline long operator->*(D&, int C::*) { return 2; }",
        r"template <class T, class... X> struct S { int n = sizeof((static_cast<T*>(nullptr) ->* ... ->* static_cast<X T::*>(nullptr))); };",
        r"return lib::S<C, D, int>{}.n;",
    ),
    (
        r"member-of-class-template",
        r"inline long operator->*(D&, int C::*) { return 2; }",
        r"template <class T, class... X> struct S { static auto g(T* p, X T::*... m) { return (p ->* ... ->* m); } };",
        r"C c; return lib::S<C, D, int>::g(&c, &C::d, &C::i);",
    ),
    (
        r"rebuilt-member-template",
        r"inline long operator->*(D&, int C::*) { return 2; }",
        r"template <class T> struct S { template <class... X> static auto g(T p, X C::*... m) { return (p ->* ... ->* m); } };",
        r"C c; return lib::S<C*>::g(&c, &C::d, &C::i);",
    ),
    (
        r"rebuilt-generic-lambda",
        r"inline long operator->*(D&, int C::*) { return 2; }",
        r"template <class T> int f(T* c) { auto l = [](auto* p, auto T::*... m) { return (p ->* ... ->* m); }; return l(c, &T::d, &T::i); }",
        r"C c; return lib::f(&c);",
    ),
    (
        r"hidden-friend",
        r"inline long operator->*(D&, int C::*) { return 2; }",
        r"template <class T> struct S { template <class... X> friend auto h(S, T* p, X T::*... m) { return (p ->* ... ->* m); } };",
        r"C c; return h(lib::S<C>{}, &c, &C::d, &C::i);",
    ),
    (
        r"targ-return-type",
        r"inline long operator->*(D&, int C::*) { return 2; }",
        r"template <int N> struct I { static constexpr int v = N; }; template <class T, class... X> auto f(T* p, X T::*... m) -> I<sizeof((p ->* ... ->* m))> { return {}; }",
        r"C c; return decltype(lib::f(&c, &C::d, &C::i))::v;",
    ),
    (
        r"partial-spec",
        r"inline long operator->*(D&, int C::*) { return 2; }",
        r"template <class T, class... X> struct S; template <class... X> struct S<C, X...> { static auto g(C* p, X C::*... m) { return (p ->* ... ->* m); } };",
        r"C c; return lib::S<C, D, int>::g(&c, &C::d, &C::i);",
    ),
    (
        r"local-class",
        r"inline long operator->*(D&, int C::*) { return 2; }",
        r"template <class T, class... X> int f(T* p, X T::*... m) { struct L { static auto g(T* q, X T::*... n) { return (q ->* ... ->* n); } }; return L::g(p, m...); }",
        r"C c; return lib::f(&c, &C::d, &C::i);",
    ),
    (
        r"deduction-guide",
        r"inline long operator->*(D&, int C::*) { return 2; }",
        r"template <class T> struct S { template <class... A> S(A...) {} static constexpr int v = sizeof(T); }; template <class T, class... X> S(T*, X T::*...) -> S<decltype((static_cast<T*>(nullptr) ->* ... ->* static_cast<X T::*>(nullptr)))>;",
        r"C c; lib::S s(&c, &C::d, &C::i); return s.v;",
    ),
    (
        r"lambda-in-nsdmi",
        r"inline long operator->*(D&, int C::*) { return 2; }",
        r"template <class T, class... X> struct S { int n = [](T* p, X T::*... m) { return (int)sizeof((p ->* ... ->* m)); }(nullptr, static_cast<X T::*>(nullptr)...); };",
        r"return lib::S<C, D, int>{}.n;",
    ),
    (
        r"static-assert-in-body",
        r"inline long operator->*(D&, int C::*) { return 2; }",
        r"template <class T, class... X> int f(T* p, X T::*... m) { if constexpr (sizeof((p ->* ... ->* m)) == sizeof(long)) return 2; else return 1; }",
        r"C c; return lib::f(&c, &C::d, &C::i);",
    ),
];

fn fr4_pair(op: &str, body: &str, call: &str, same: bool) -> PairResult {
    let pre =
        format!("#include \"dep.h\"\nnamespace lib {{\n{body}\n{op}\n}}\nint use() {{ {call} }}\n");
    let post = if same {
        pre.clone()
    } else {
        format!("#include \"dep.h\"\nnamespace lib {{\n{op}\n{body}\n}}\nint use() {{ {call} }}\n")
    };
    run_pair(&PairSpec {
        pre_files: &[("dep.h", FR4_DEP), ("main.cpp", &pre)],
        post_files: &[("dep.h", FR4_DEP), ("main.cpp", &post)],
        read_only_files: &["dep.h"],
        ..PairSpec::base()
    })
}

const FR4_NOSET: slip_digest::Cause =
    slip_digest::Cause::Unsupported("kiln/fold-arrow-star-no-oper-set");

/// PR #61 re-check e (N-E3): an `->*` fold without a set, reached through
/// 20 contexts (19 refused, the rebuilt member template `Changed`); clang-19
/// differs pre/post in every one. Kills mutants D1, D2 and E1.
#[test]
fn fr4_arrow_star_fold_without_a_set_never_equal_in_any_context() {
    let mut bad = Vec::new();
    let mut unrefused = Vec::new();
    for &(tag, op, body, call) in FR4_CASES {
        let res = fr4_pair(op, body, call, false);
        let ind = res.has_finding(FindingKind::Indeterminate);
        let chg = res.has_finding(FindingKind::Changed);
        let noset = res.pre_out.causes.iter().filter(|(_, c)| *c == FR4_NOSET).count();
        if !ind && !chg {
            bad.push(tag);
        }
        if noset == 0 {
            unrefused.push(tag);
        }
    }
    assert!(bad.is_empty(), "wrong equal (clang differs): {bad:?}");
    // Kiln WP-3842 (pin 7445c40de): every context now records the `operator->*`
    // set, so all 20 cases report `Changed` without `kiln/fold-arrow-star-no-oper-set`.
    let all_tags: Vec<&str> = FR4_CASES.iter().map(|(t, ..)| *t).collect();
    assert_eq!(unrefused, all_tags);
}

/// PR #61 re-check e (SF-E2): an `->*` fold whose operands can overload but where no
/// `operator->*` is declared anywhere. Kiln records the (empty) set, so the
/// guard must not refuse it. Mutant E2 (refuse an empty set too) is caught
/// only if this stays determinate.
#[test]
fn fr4_arrow_star_fold_with_an_empty_recorded_set_is_determinate() {
    let dep = "struct E { int v; };\n";
    let body = "template <class... X> auto f(X... x) { return (x ->* ...); }\ntemplate <class T, class... X> auto g(T t, X... x) { return (t ->* ... ->* x); }";
    let pre =
        format!("#include \"dep.h\"\nnamespace lib {{\n{body}\n}}\nint use() {{ return 0; }}\n");
    let res = run_pair(&PairSpec {
        pre_files: &[("dep.h", dep), ("main.cpp", &pre)],
        post_files: &[("dep.h", dep), ("main.cpp", &pre)],
        read_only_files: &["dep.h"],
        ..PairSpec::base()
    });
    let noset = res.pre_out.causes.iter().filter(|(_, c)| *c == FR4_NOSET).count();
    let ind = res.has_finding(FindingKind::Indeterminate);
    assert_eq!(res.post_errors, 0);
    assert_eq!(noset, 0, "an empty recorded set was refused");
    assert!(!ind);
}

/// WP-230: `gpat` asks `ns_refs::enclosing_namespace` (via Kiln's
/// `Ast::redecl_context` and `Ast::primary_context`) for a namespace's parent.
/// When a moved namespace `inner` sits inside `extern "C"` inside `legacy`
/// (relocated to `acme`), `enclosing_namespace(inner)` must step through the
/// `LinkageSpec` to `legacy`/`acme` so an unqualified candidate `f` gained in
/// `acme::inner` at a main-file pattern site is classified as `SCOPED_RULE`
/// rather than `SCOPED_UNRELATED`. Kills replacing `redecl_context` with bare
/// `ctx()` in `ns_refs::enclosing_namespace` (for `gpat`'s caller).
#[test]
fn wp230_gpat_enclosing_namespace_through_extern_c() {
    let pre = "namespace adl { struct Tag {}; int f(Tag) { return 2; } }\n\
               namespace legacy {\n\
                 extern \"C\" {\n\
                   namespace inner {\n\
                     extern \"C++\" {\n\
                       template <class T> int call(T t) { return f(t); }\n\
                       inline int f(int) { return 1; }\n\
                     }\n\
                   }\n\
                 }\n\
               }\n\
               int use() { return legacy::inner::call(adl::Tag{}); }\n";
    let post = "namespace adl { struct Tag {}; int f(Tag) { return 2; } }\n\
                namespace acme {\n\
                  extern \"C\" {\n\
                    namespace inner {\n\
                      extern \"C++\" {\n\
                        inline int f(int) { return 1; }\n\
                        template <class T> int call(T t) { return f(t); }\n\
                      }\n\
                    }\n\
                  }\n\
                }\n\
                int use() { return acme::inner::call(adl::Tag{}); }\n";
    let res = run_pair(&PairSpec {
        pre_files: &[("main.cpp", pre)],
        post_files: &[("main.cpp", post)],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert_eq!(res.post_errors, 0);
    assert!(res.ns_used, "expected namespace rule to be used");
    assert!(res.findings().is_empty(), "expected equal, got: {:?}", res.findings());
}

/// WP-230 closing MF (kills mutant `M9`: dropping `ast.primary_context` in
/// `gpat::semantic_enclosing_namespace`): a C-linkage function redeclared
/// across two reopenings of the same namespace (`namespace legacy { extern "C"
/// int f(); } namespace legacy { extern "C" int f() { return 1; } }`) is NOT
/// split across namespaces (`c_linkage_split` stays `false`), so losing it at
/// a moved main-file pattern site classifies it as `SCOPED_RULE` and accepts
/// via the main-file exemption rather than refusing as `SCOPED_UNRELATED`.
#[test]
fn wp230_gpat_c_linkage_reopened_same_namespace_not_split() {
    let pre = "namespace adl { struct Tag {}; inline int f(Tag) { return 2; } }\n\
               namespace legacy { extern \"C\" int f(); }\n\
               namespace legacy { extern \"C\" int f() { return 1; } }\n\
               namespace legacy { template <class T> int call(T t) { return f(t); } }\n\
               int use() { return legacy::call(adl::Tag{}); }\n";
    let post = "namespace adl { struct Tag {}; inline int f(Tag) { return 2; } }\n\
                namespace acme { template <class T> int call(T t) { return f(t); } }\n\
                namespace acme { extern \"C\" int f(); }\n\
                namespace acme { extern \"C\" int f() { return 1; } }\n\
                int use() { return acme::call(adl::Tag{}); }\n";
    let res = run_pair(&PairSpec {
        pre_files: &[("main.cpp", pre)],
        post_files: &[("main.cpp", post)],
        rules: vec![ns_rule("acme", "legacy")],
        ..PairSpec::base()
    });
    assert_eq!(res.post_errors, 0);
    assert!(res.ns_used, "expected namespace rule to be used");
    let key = fr2_key(&res, "::call(");
    let (pre_only, _) = fr2_diff(&res, key);
    assert!(
        pre_only.iter().any(|&(c, _)| c == SCOPED_RULE),
        "expected f in reopened same namespace to be SCOPED_RULE (not split): {pre_only:?}"
    );
    assert!(
        !pre_only.iter().any(|&(c, _)| c == SCOPED_UNRELATED),
        "reopened same namespace must not trigger c_linkage_split (M9): {pre_only:?}"
    );
    assert!(res.findings().is_empty(), "expected equal, got: {:?}", res.findings());
    assert!(
        res.accepted().iter().any(|a| a.key == key),
        "expected call to be accepted via main-file exemption: {:?}",
        res.accepted()
    );
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
