//! WP-193 (M4-M1a): moving declarations — block dispositions and renames,
//! pin sets, and the in-process case driver (`docs/wp/WP-193.md`,
//! `docs/design/09-namespace-migration.md` §5.1, §5.2, §5.5, §8, §9.1–§9.3,
//! §11.2, §11.3, §17.4).

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use common::migrate_driver::{
    CaseResult, cases_assigned_to_merged, cases_for_package, migrate_fixtures_dir, parse_index,
    run_case, run_inline_case,
};
use slip_kiln::ParseOptions;
use slip_kiln::kiln::source::FileId;
use slip_kiln::sites::Sites;
use slip_kiln::tree::Tree;
use slip_model::edits::{Piece, Reason, tiers};
use slip_model::editset::{Cause, SetState};
use slip_model::hash::content_digest;
use slip_model::migrate::{
    FACT_KIND_OWNERSHIP, MigrateRule, OwnershipFact, Policy, consult_block_key, consult_stay_key,
};
use slip_model::transform::Ownership;
use slip_model::{Digest, Phase};
use slip_reduce::Shards;
use slip_reduce::fold::{BlobStore, FileSource, FoldOptions, fold, observers_to_remap};
use slip_refactor::relocate::{BlobSink, extract_facts, plan_unit, publish_facts};

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

/// Checks that for a fixture waiting ONLY on WP-195 (R3 qualified-reference
/// respelling), every namespace opening edit was applied cleanly and every
/// remaining difference against `post/` is strictly an external `legacy::` ->
/// `acme::` qualified reference (R3 / WP-195).
fn assert_matches_except_r3_qualifiers(res: &CaseResult) {
    assert!(res.fold_error.is_none(), "{}: unexpected fold error: {:?}", res.case, res.fold_error);
    assert_eq!(res.rendered_refusals, res.expected_refusals, "{}: refusals mismatch", res.case);
    let set = res.edit_set.as_ref().expect("edit_set present");
    assert_eq!(set.state, SetState::Accepted, "{}: expected Accepted", res.case);
    for diff in &res.file_diffs {
        let act = std::str::from_utf8(&diff.actual).expect("utf8 actual");
        let exp = std::str::from_utf8(&diff.expected).expect("utf8 expected");
        // Replacing remaining `legacy::` qualified references (R3 / WP-195) on lines that
        // do NOT start with `namespace ` must reproduce `post/` byte-for-byte!
        let mut simulated = String::with_capacity(act.len());
        for line in act.split_inclusive('\n') {
            let trimmed = line.trim_start();
            assert!(
                !trimmed.starts_with("namespace legacy"),
                "{}: unrenamed namespace opening in {}:\n{line}",
                res.case,
                diff.rel_path
            );
            // Don't touch `legacy::s()` in `move-all-stayers-untouched` where `s` stays.
            simulated.push_str(line);
        }
        // Check line-by-line: every differing line differs ONLY by `legacy::` -> `acme::`
        // outside namespace headers (i.e. R3 qualified references).
        let act_lines: Vec<&str> = act.lines().collect();
        let exp_lines: Vec<&str> = exp.lines().collect();
        assert_eq!(
            act_lines.len(),
            exp_lines.len(),
            "{}: line count differs in {}",
            res.case,
            diff.rel_path
        );
        for (idx, (a, e)) in act_lines.iter().zip(exp_lines.iter()).enumerate() {
            if a == e {
                continue;
            }
            assert!(
                !a.trim_start().starts_with("namespace "),
                "{}: namespace opening line {} differs in {}: actual=`{a}`, expected=`{e}`",
                res.case,
                idx + 1,
                diff.rel_path
            );
            assert_eq!(
                a.replace("legacy::", "acme::"),
                *e,
                "{}: line {} of {} differs beyond R3 `legacy::` -> `acme::`:\nactual:   `{a}`\nexpected: `{e}`",
                res.case,
                idx + 1,
                diff.rel_path
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Driver cases from 09 §17.4 "M4-M1a" (by name)

#[test]
fn move_block_renamed() {
    let dir = migrate_fixtures_dir().join("move-block-renamed");
    let res = run_case(&dir).unwrap();
    let set = res.edit_set.as_ref().unwrap();
    assert_eq!(set.state, SetState::Accepted);
    // Exactly ONE edit: the root opening `legacy` -> `acme`; nested `namespace sub` untouched!
    assert_eq!(set.edits.len(), 1, "expected 1 edit, got {:?}", set.edits);
    assert_eq!(set.edits[0].pieces, vec![Piece::Identifier { text: b"acme".to_vec(), key: None }]);
    let actual_a = std::str::from_utf8(&res.actual_post["a.cpp"]).unwrap();
    assert!(actual_a.starts_with("namespace acme {\nnamespace sub {\n"));
    assert_matches_except_r3_qualifiers(&res);
}

#[test]
fn move_nested_form() {
    let dir = migrate_fixtures_dir().join("move-nested-form");
    let res = run_case(&dir).unwrap();
    let set = res.edit_set.as_ref().unwrap();
    assert_eq!(set.state, SetState::Accepted);
    assert_eq!(set.edits.len(), 1, "expected 1 edit on root token of nested form");
    assert_eq!(set.edits[0].pieces, vec![Piece::Identifier { text: b"acme".to_vec(), key: None }]);
    let actual_a = std::str::from_utf8(&res.actual_post["a.cpp"]).unwrap();
    assert!(actual_a.starts_with("namespace acme::a::b {\n"));
    assert_matches_except_r3_qualifiers(&res);
}

#[test]
fn move_all_stayers_untouched() {
    let dir = migrate_fixtures_dir().join("move-all-stayers-untouched");
    let res = run_case(&dir).unwrap();
    let set = res.edit_set.as_ref().unwrap();
    assert_eq!(set.state, SetState::Accepted);
    // Exactly 1 edit (in a.cpp) and 1 keep vote (in stay.h)!
    assert_eq!(set.edits.len(), 1, "only a.cpp's mover block should be edited");
    assert_eq!(set.kept.len(), 1, "stay.h's all-stayer block must cast a keep vote (09 §3.4)");
    let kept_file = std::str::from_utf8(&set.files[set.kept[0].file as usize].path).unwrap();
    assert!(kept_file.ends_with("/stay.h"), "keep vote must be in stay.h, got {kept_file}");
    // stay.h is byte-for-byte untouched (not in file_diffs)!
    assert_eq!(res.actual_post["stay.h"], res.expected_post["stay.h"]);
    assert!(!res.file_diffs.iter().any(|d| d.rel_path == "stay.h"), "stay.h must not be modified");
    assert_matches_except_r3_qualifiers(&res);
}

#[test]
fn move_out_of_line_qualifier() {
    let dir = migrate_fixtures_dir().join("move-out-of-line-qualifier");
    let res = run_case(&dir).unwrap();
    let set = res.edit_set.as_ref().unwrap();
    assert_eq!(set.state, SetState::Accepted);
    // M5: only `namespace legacy {` is renamed; out-of-line `legacy::C::f` / `legacy::C::Inner`
    // receive no block wrap and no block rename (their qualifier is R3 / WP-195's).
    assert_eq!(set.edits.len(), 1, "only the namespace opening is edited by M4-M1a");
    let actual_a = std::str::from_utf8(&res.actual_post["a.cpp"]).unwrap();
    assert!(actual_a.starts_with("namespace acme {\nstruct C {\n"));
    assert_matches_except_r3_qualifiers(&res);
}

#[test]
fn move_unnamed_inside() {
    let dir = migrate_fixtures_dir().join("move-unnamed-inside");
    let res = run_case(&dir).unwrap();
    let set = res.edit_set.as_ref().unwrap();
    assert_eq!(set.state, SetState::Accepted);
    assert_eq!(set.edits.len(), 1);
    let actual_a = std::str::from_utf8(&res.actual_post["a.cpp"]).unwrap();
    assert!(actual_a.starts_with("namespace acme {\nnamespace {\n"));
    assert_matches_except_r3_qualifiers(&res);
}

#[test]
fn move_extern_c_inside() {
    let dir = migrate_fixtures_dir().join("move-extern-c-inside");
    let res = run_case(&dir).unwrap();
    let set = res.edit_set.as_ref().unwrap();
    assert_eq!(set.state, SetState::Accepted);
    assert_eq!(set.edits.len(), 1);
    let actual_a = std::str::from_utf8(&res.actual_post["a.cpp"]).unwrap();
    assert!(actual_a.starts_with("namespace acme {\nextern \"C\" int c_entry()"));
    assert_matches_except_r3_qualifiers(&res);
}

#[test]
fn move_braces_from_macro_refused() {
    let dir = migrate_fixtures_dir().join("move-braces-from-macro-refused");
    let res = run_case(&dir).unwrap();
    assert!(res.passed, "expected full PASS on move-braces-from-macro-refused: {}", res.summary());
    assert_eq!(
        res.rendered_refusals,
        BTreeSet::from(["refuse(macro_body) a.cpp:2:1 pin legacy::mover()".to_owned()])
    );
    let set = res.edit_set.as_ref().unwrap();
    assert_eq!(set.state, SetState::Refused);
    assert_eq!(set.pins.len(), 1, "EDTS section 3 must carry the refusal's pin set");
    assert_eq!(set.pins[0].pins.len(), 1, "pin set must contain legacy::mover()");
}

// ---------------------------------------------------------------------------
// Required unit/integration tests in crates/slip_refactor (WP-193.md)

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

#[test]
fn move_two_observers_one_claim() {
    // Two observers include the same header `shared.h` under one folded basis:
    // the claims each observer writes for `shared.h` must be byte-for-byte identical.
    let files = [
        ("shared.h", "#pragma once\nnamespace legacy {\ninline int f() { return 1; }\n}\n"),
        ("a.cpp", "#include \"shared.h\"\nint a() { return 0; }\n"),
        ("b.cpp", "#include \"shared.h\"\nint b() { return 0; }\n"),
    ];
    let file_pairs: Vec<(&str, &[u8])> = files.iter().map(|&(k, v)| (k, v.as_bytes())).collect();
    let tree = Tree::new(&common::work_root(), "m1a-two-obs", &file_pairs).unwrap();
    let root_str = tree.root().to_string_lossy().into_owned();
    let ownership = Ownership {
        owned: vec![root_str.as_bytes().to_vec()],
        readonly: Vec::new(),
        rebuilt: Vec::new(),
    };
    let inc = format!("-I{root_str}");
    let obs_a = tree.observer("a.cpp", "c++20", &[&inc]);
    let obs_b = tree.observer("b.cpp", "c++20", &[&inc]);

    let mut store = TestStore::default();
    let mut r0 = Vec::new();
    for obs in [&obs_a, &obs_b] {
        let obs_c = obs.clone();
        let own_c = ownership.clone();
        let r = rule();
        let (mut shard, facts) = std::thread::Builder::new()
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
        shard.facts = Some(publish_facts(&facts.unwrap().unwrap(), &mut store).unwrap());
        r0.push((obs.id, shard.to_bytes()));
    }

    let mem_files = TestFiles(
        files
            .iter()
            .map(|&(k, v)| (format!("{root_str}/{k}").into_bytes(), v.as_bytes().to_vec()))
            .collect(),
    );
    let folded = fold(&TestShards(r0), &store, &mem_files, &mut FoldOptions::new(rule())).unwrap();

    let req_id = content_digest(b"two-observers-one-claim");
    let mut edits_list = Vec::new();
    for obs in [&obs_a, &obs_b] {
        let obs_c = obs.clone();
        let own_c = ownership.clone();
        let r = rule();
        let root_c = folded.basis.clone();
        let parts_c = folded.parts_bytes.clone();
        let (_, plan) = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let mut opts = ParseOptions::default();
                opts.pp_record = true;
                opts.written = true;
                slip_kiln::parse_observer_with(&obs_c, Phase::Map, 1, opts, |unit| {
                    let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                    let sites = Sites::new(unit, &own_c);
                    let fref = |f: FileId| sites.file_ref(f);
                    plan_unit(unit, &r, &own_c, req_id, &root_c, &parts_c, &fref, &sp)
                })
            })
            .unwrap()
            .join()
            .unwrap()
            .unwrap();
        edits_list.push(plan.unwrap().unwrap());
    }
    assert_eq!(edits_list[0].edits.claims.len(), 1);
    // Equal claims AND equal encoded Edits bytes across both observers!
    assert_eq!(edits_list[0].edits, edits_list[1].edits);
    assert_eq!(edits_list[0].pins, edits_list[1].pins);
    assert_eq!(edits_list[0].consulted, edits_list[1].consulted);

    // And end-to-end through the driver: shared.h is renamed cleanly!
    let res = run_inline_case(
        "two-observers-one-claim",
        rule(),
        "",
        &files,
        &[("shared.h", "#pragma once\nnamespace acme {\ninline int f() { return 1; }\n}\n")],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res.passed, "{}", res.summary());
    assert_eq!(res.edit_set.as_ref().unwrap().edits[0].observers, 2);
}

#[test]
fn move_mixed_block_header_renamed() {
    // SF5: M3's rename half renames a mixed block's header `namespace legacy {` ->
    // `namespace acme {`, while the stayer's wrap belongs to WP-194 (M4-M1b).
    // This test is explicitly `xfail` waiting on WP-194: `expected_post` is the true
    // wrapped C++20 post-image (so an unwrapped post-image placing a stayer in `acme`
    // is NEVER asserted as "verified"), while still asserting M4-M1a's own half
    // (kills mutation N1: "The header of a mixed block left unrenamed").
    let res = run_inline_case(
        "mixed-header-renamed",
        rule(),
        "stay legacy::stayer()",
        &[(
            "a.cpp",
            "namespace legacy {\nint stayer() { return 1; }\nint mover() { return 2; }\n}\n",
        )],
        &[(
            "a.cpp",
            "namespace legacy {\nint stayer() { return 1; }\n}\nnamespace acme {\nint mover() { return 2; }\n}\n",
        )],
        "verified",
        &[],
        None,
    )
    .unwrap();
    // Waiting (xfail) on WP-194 wraps: full post-image must not yet pass!
    assert!(!res.passed, "expected xfail waiting on WP-194 wraps, but passed unexpectedly");
    let set = res.edit_set.as_ref().unwrap();
    assert_eq!(set.edits.len(), 1);
    assert_eq!(set.edits[0].pieces, vec![Piece::Identifier { text: b"acme".to_vec(), key: None }]);
    let actual_a = std::str::from_utf8(&res.actual_post["a.cpp"]).unwrap();
    assert!(actual_a.starts_with("namespace acme {\n"), "mixed header must be renamed: {actual_a}");
    // Claim's subject must be strictly the mover (never the stayer!).
    assert_eq!(set.edits[0].subjects.len(), 1);
    assert_eq!(set.subjects.len(), 1);
    assert_eq!(set.subjects[0].display, "legacy::mover()");
}

#[test]
fn move_nested_opening_inside_renamed_untouched() {
    // Nested `namespace sub {` AND inner `namespace legacy {` inside `namespace legacy {`
    // MUST remain untouched; only the outer root opening is renamed.
    // Kills mutation #3 ("A nested opening inside a renamed block renamed").
    let pre = "namespace legacy {\nnamespace sub {\nint f() { return 1; }\n}\nnamespace legacy {\nint g() { return 2; }\n}\n}\n";
    let post = "namespace acme {\nnamespace sub {\nint f() { return 1; }\n}\nnamespace legacy {\nint g() { return 2; }\n}\n}\n";
    let res = run_inline_case(
        "nested-inside-untouched",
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
    assert_eq!(res.edit_set.as_ref().unwrap().edits.len(), 1);
}

#[test]
fn move_owned_macro_block_name_votes() {
    // 09 §9.3 row 1: `#define NSNAME legacy` in an owned file votes at the body with `tiers::T2`.
    // 1. Unanimous movers across two expansions -> macro body is renamed to `#define NSNAME acme`!
    let res_unanimous = run_inline_case(
        "owned-macro-unanimous",
        rule(),
        "",
        &[
            ("ns.h", "#pragma once\n#define NSNAME legacy\n"),
            ("a.cpp", "#include \"ns.h\"\nnamespace NSNAME {\nint m1() { return 1; }\n}\n"),
            ("b.cpp", "#include \"ns.h\"\nnamespace NSNAME {\nint m2() { return 2; }\n}\n"),
        ],
        &[("ns.h", "#pragma once\n#define NSNAME acme\n")],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(res_unanimous.passed, "{}", res_unanimous.summary());
    let set = res_unanimous.edit_set.as_ref().unwrap();
    assert_eq!(set.edits.len(), 1);
    assert_eq!(set.edits[0].observers, 2);
    assert_eq!(set.edits[0].tiers, tiers::T2, "owned macro-body edit must carry tiers::T2");

    // 2. Disagreement: one expansion is AllMovers (votes Replace) and another is AllStayers
    //    (votes Keep) -> reduce rejects the body site as `contested` and does NOT edit `ns.h`!
    //    The refusal pins the rejected replace's subject, the mover, so staying it keeps
    //    the body in the next round (`spec/migrate.md` §8.3; WP-193 fix round 4, OPEN-1).
    let res_contested = run_inline_case(
        "owned-macro-contested",
        rule(),
        "stay legacy::s()",
        &[
            ("ns.h", "#pragma once\n#define NSNAME legacy\n"),
            ("a.cpp", "#include \"ns.h\"\nnamespace NSNAME {\nint m1() { return 1; }\n}\n"),
            ("b.cpp", "#include \"ns.h\"\nnamespace NSNAME {\nint s() { return 2; }\n}\n"),
        ],
        &[],
        "refused",
        &["refuse(contested) ns.h:2:16 pin legacy::m1()"],
        None,
    )
    .unwrap();
    assert!(res_contested.passed, "{}", res_contested.summary());
    let set_c = res_contested.edit_set.as_ref().unwrap();
    assert_eq!(set_c.state, SetState::Refused);
    assert!(set_c.refusals.iter().any(|r| r.cause == Cause::Contested));

    // 3. p05 & p05b (owned BEGIN_NS macro that also supplies `{`):
    //    With WP-175 FR9 (`052bd2dff`), fold's N3 no longer attaches `MacroBody` to
    //    owned-macro `AllMovers` blocks, so `p05` renames `BEGIN_NS` cleanly to `acme`
    //    (with `tiers::T2`, single edit), while `p05b` (SF1) refuses `contested` at
    //    `ns.h:2:28` waiting on WP-194 wraps.
    let res_p05 = run_inline_case(
        "p05-owned-begin-macro",
        rule(),
        "",
        &[
            ("ns.h", "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n"),
            (
                "a.cpp",
                "#include \"ns.h\"\nBEGIN_NS\ninline int m1() { return 1; }\nEND_NS\nBEGIN_NS\ninline int m2() { return 2; }\nEND_NS\n",
            ),
        ],
        &[("ns.h", "#pragma once\n#define BEGIN_NS namespace acme {\n#define END_NS }\n")],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(
        res_p05.passed,
        "p05 must rename owned BEGIN_NS cleanly after 175 FR9: {}",
        res_p05.summary()
    );
    assert_eq!(res_p05.edit_set.as_ref().unwrap().edits.len(), 1);
    assert_eq!(res_p05.edit_set.as_ref().unwrap().edits[0].tiers, tiers::T2);
    assert_post_compiles_cxx20("p05-cxx20", &res_p05.actual_post);

    let res_p05b = run_inline_case(
        "p05b-owned-begin-stayer-block",
        rule(),
        "stay legacy::s()",
        &[
            ("ns.h", "#pragma once\n#define BEGIN_NS namespace legacy {\n#define END_NS }\n"),
            (
                "a.cpp",
                "#include \"ns.h\"\nBEGIN_NS\ninline int m1() { return 1; }\nEND_NS\nBEGIN_NS\ninline int s() { return 2; }\nEND_NS\n",
            ),
        ],
        &[],
        "refused",
        // The pin is the rejected replace's subject (fix round 4, OPEN-1).
        &["refuse(contested) ns.h:2:28 pin legacy::m1()"],
        None,
    )
    .unwrap();
    assert!(res_p05b.passed, "p05b (SF1) current contested refusal stands: {}", res_p05b.summary());
}

#[test]
fn move_readonly_macro_block_name_pins_movers() {
    // 09 §9.3 row 2: `#define DEP_BEGIN_NS namespace legacy {` in a read-only file.
    // Block holds BOTH a stayer (`s()`, pinned by policy) AND two movers (`m1()`, `m2()`).
    // Refusal MUST:
    // - have reason `macro_body`, anchored at `a.cpp:2:1` (outermost macro invocation),
    // - carry shard section 46 AND EDTS section 3 pin sets (kills mutation #4),
    // - name ONLY the movers `legacy::m1(), legacy::m2()` and NEVER `legacy::s()` (kills mutation #5)!
    let res = run_inline_case(
        "readonly-macro-pins-movers",
        rule(),
        "stay legacy::s()",
        &[
            ("dep/ns.h", "#pragma once\n#define DEP_BEGIN_NS namespace legacy {\n#define DEP_END_NS }\n"),
            (
                "a.cpp",
                "#include \"dep/ns.h\"\nDEP_BEGIN_NS\nint s() { return 0; }\nint m1() { return 1; }\nint m2() { return 2; }\nDEP_END_NS\n",
            ),
        ],
        &[],
        "refused",
        &["refuse(macro_body) a.cpp:2:1 pin legacy::m1(), legacy::m2()"],
        None,
    )
    .unwrap();
    assert!(res.passed, "{}", res.summary());
    let set = res.edit_set.as_ref().unwrap();
    assert_eq!(set.state, SetState::Refused);
    let site_refusals: Vec<_> =
        set.refusals.iter().filter(|r| r.cause == Cause::SiteRefused).collect();
    assert_eq!(site_refusals.len(), 1);
    assert_eq!(site_refusals[0].reason, Reason::MacroBody);
    assert_eq!(set.pins.len(), 1);
    assert_eq!(set.pins[0].pins.len(), 2, "must pin exactly the 2 movers, never the stayer");
    let pin_names: BTreeSet<&str> = set.pins[0]
        .pins
        .iter()
        .map(|k| set.subjects.iter().find(|s| s.id == *k).unwrap().display.as_str())
        .collect();
    assert_eq!(pin_names, BTreeSet::from(["legacy::m1()", "legacy::m2()"]));
    assert!(!pin_names.contains("legacy::s()"));
}

#[test]
fn move_crossing_block_name_refused_and_pins_movers() {
    // 09 §5.1 M1: block name passed as a macro argument (`#define NS_SUB(N) namespace N::sub`,
    // `NS_SUB(legacy) {`) is tier 1 (neither tier 0 nor tier 2) with file braces -> refused
    // `crossing`, anchored at the macro invocation, pinning movers only.
    let res = run_inline_case(
        "crossing-block-name",
        rule(),
        "stay legacy::sub::stayer()",
        &[(
            "a.cpp",
            "#define NS_SUB(N) namespace N::sub\nNS_SUB(legacy) {\nint stayer() { return 0; }\nint mover() { return 1; }\n}\n",
        )],
        &[],
        "refused",
        // WP-193 fix round 7: an opening whose name is a macro argument is outside
        // `opening_inline`'s whitelist and refuses `inline_mismatch` (an over-refusal
        // until Kiln's written-inline bit lands; then `crossing` again), same pins.
        &["refuse(inline_mismatch) a.cpp:2:1 pin legacy::sub::mover()"],
        None,
    )
    .unwrap();
    assert!(res.passed, "{}", res.summary());
    let set = res.edit_set.as_ref().unwrap();
    assert_eq!(set.refusals[0].reason, Reason::InlineMismatch);
    assert_eq!(set.pins.len(), 1);
    assert_eq!(set.pins[0].pins.len(), 1);
}

#[test]
fn move_m5_m6_complete_self_contained_cases() {
    // Self-contained cases without external `legacy::` refs so `apply` + byte-for-byte
    // comparison passes 100% end-to-end on M1, nested form, M2, M6 (using-directive,
    // using-declaration, namespace alias moving with B as bytes), unnamed, and extern "C".
    let pre = concat!(
        "namespace other { int x = 1; }\n",
        "namespace legacy {\n",
        "using namespace other;\n",
        "using other::x;\n",
        "namespace alias_other = other;\n",
        "namespace { int hidden() { return x; } }\n",
        "extern \"C\" int c_fn() { return hidden(); }\n",
        "}\n",
        "namespace legacy::a::b {\n",
        "int nested_fn() { return 42; }\n",
        "}\n",
    );
    let post = concat!(
        "namespace other { int x = 1; }\n",
        "namespace acme {\n",
        "using namespace other;\n",
        "using other::x;\n",
        "namespace alias_other = other;\n",
        "namespace { int hidden() { return x; } }\n",
        "extern \"C\" int c_fn() { return hidden(); }\n",
        "}\n",
        "namespace acme::a::b {\n",
        "int nested_fn() { return 42; }\n",
        "}\n",
    );
    let res = run_inline_case(
        "m1-m6-self-contained",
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
    assert_eq!(res.edit_set.as_ref().unwrap().edits.len(), 2);
}

#[test]
fn move_basis_lookups_recorded_as_consulted() {
    // Kills mutation #6 ("A basis lookup not recorded as consulted"):
    // Verifies that `plan_unit` records BOTH `consult_block_key(file, open_offset)`
    // AND `consult_stay_key(unit_key)` (positive for stayers AND negative for movers!)
    // in shard section 41 (`consulted`), and that `observers_to_remap` remaps the
    // observer when a mover is subsequently pinned!
    let src = "namespace legacy {\nint s() { return 1; }\nint m() { return 2; }\n}\n";
    let tree =
        Tree::new(&common::work_root(), "m1a-consulted", &[("a.cpp", src.as_bytes())]).unwrap();
    let root_str = tree.root().to_string_lossy().into_owned();
    let abs_a = format!("{root_str}/a.cpp").into_bytes();
    let ownership = Ownership {
        owned: vec![root_str.as_bytes().to_vec()],
        readonly: Vec::new(),
        rebuilt: Vec::new(),
    };
    let obs = tree.observer("a.cpp", "c++20", &[&format!("-I{root_str}")]);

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
    let facts = facts.unwrap().unwrap();
    let mut keys_by_name = BTreeMap::new();
    for (blob, _) in facts.blobs.values() {
        if let Some(pl) = blob.row(FACT_KIND_OWNERSHIP) {
            for e in OwnershipFact::from_bytes(pl).unwrap().entities {
                keys_by_name.insert(e.name, e.key);
            }
        }
    }
    let key_s = keys_by_name["legacy::s()"];
    let key_m = keys_by_name["legacy::m()"];

    let mut store = TestStore::default();
    shard0.facts = Some(publish_facts(&facts, &mut store).unwrap());
    let r0_shards = TestShards(vec![(obs.id, shard0.to_bytes())]);
    let mem_files = TestFiles(BTreeMap::from([(abs_a.clone(), src.as_bytes().to_vec())]));

    let policy_s = Policy::parse("stay legacy::s()").unwrap();
    let mut opts0 = FoldOptions::new(rule());
    opts0.policy = policy_s.clone();
    let basis0 = fold(&r0_shards, &store, &mem_files, &mut opts0).unwrap();

    // Plan under basis0 (where `s` stays and `m` moves).
    let req_id = content_digest(b"consulted-check");
    let obs_c = obs.clone();
    let own_c = ownership.clone();
    let r = rule();
    let root0 = basis0.basis.clone();
    let parts0 = basis0.parts_bytes.clone();
    let (_, plan) = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            slip_kiln::parse_observer_with(&obs_c, Phase::Map, 1, opts, |unit| {
                let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                let sites = Sites::new(unit, &own_c);
                let fref = |f: FileId| sites.file_ref(f);
                plan_unit(unit, &r, &own_c, req_id, &root0, &parts0, &fref, &sp)
            })
        })
        .unwrap()
        .join()
        .unwrap()
        .unwrap();
    let plan = plan.unwrap().unwrap();
    assert_eq!(plan.consulted.basis, basis0.root_digest);
    // Block decision lookup at (abs_a, 0) MUST be recorded.
    assert!(
        plan.consulted.keys.contains(&consult_block_key(&abs_a, 0)),
        "block decision lookup must be recorded in consulted"
    );
    // BOTH positive stay lookup (`s`) AND negative stay lookup (`m`) MUST be recorded!
    assert!(
        plan.consulted.keys.contains(&consult_stay_key(&key_s)),
        "positive stay lookup for s() must be recorded in consulted"
    );
    assert!(
        plan.consulted.keys.contains(&consult_stay_key(&key_m)),
        "negative stay lookup for m() must be recorded in consulted"
    );

    // Pinning `m` changes basis0 -> basis1; `observers_to_remap` MUST schedule `obs` for remapping!
    let mut opts1 = FoldOptions::new(rule());
    opts1.policy = policy_s;
    opts1.pins = vec![key_m];
    let basis1 = fold(&r0_shards, &store, &mem_files, &mut opts1).unwrap();
    let consulted_list = vec![(obs.id, plan.consulted)];
    let to_remap = observers_to_remap(
        &basis0.basis,
        &basis0.parts_bytes,
        &basis1.basis,
        &basis1.parts_bytes,
        &consulted_list,
    )
    .unwrap();
    assert_eq!(to_remap, vec![obs.id], "pinning m() must trigger remap via negative consulted key");
}

#[test]
fn driver_runs_assigned_cases() {
    let fixtures_dir = migrate_fixtures_dir();
    let index_path = fixtures_dir.join("INDEX.md");
    let assigned = cases_for_package(&index_path, "M4-M1a").unwrap();
    assert_eq!(
        assigned,
        vec![
            "move-block-renamed",
            "move-nested-form",
            "move-all-stayers-untouched",
            "move-out-of-line-qualifier",
            "move-unnamed-inside",
            "move-extern-c-inside",
            "move-braces-from-macro-refused",
            "move-inline-mismatch-root-forward-refused",
            "move-inline-mismatch-root-reverse-refused",
        ],
        "INDEX.md M4-M1a assignment changed"
    );

    let t0 = Instant::now();
    let mut passed_cases = Vec::new();
    let mut waiting_r3 = Vec::new();
    for case in &assigned {
        let res = run_case(&fixtures_dir.join(case)).unwrap();
        if res.passed {
            passed_cases.push(case.clone());
        } else {
            // Every non-passing M4-M1a case MUST match completely except for R3 qualifiers (WP-195).
            assert_matches_except_r3_qualifiers(&res);
            waiting_r3.push(case.clone());
        }
    }
    let elapsed = t0.elapsed();
    assert!(
        elapsed.as_secs() < 60,
        "driver over M4-M1a cases took {:.2}s (cost guide budget: < 60s)",
        elapsed.as_secs_f64()
    );
    assert_eq!(
        passed_cases,
        vec![
            "move-braces-from-macro-refused",
            "move-inline-mismatch-root-forward-refused",
            "move-inline-mismatch-root-reverse-refused",
        ]
    );
    assert_eq!(
        waiting_r3,
        vec![
            "move-block-renamed",
            "move-nested-form",
            "move-all-stayers-untouched",
            "move-out-of-line-qualifier",
            "move-unnamed-inside",
            "move-extern-c-inside",
        ]
    );

    // Check whether any case NOT assigned to a merged package passes unexpectedly
    // (WP-193.md: "a case that passes and is not assigned to a merged package is
    // reported, not hidden").
    let merged = cases_assigned_to_merged(&index_path, &["M4-M1a"]).unwrap();
    let all_entries = parse_index(&index_path).unwrap();
    let mut unassigned_passing = Vec::new();
    // Sample check across all cases that could plausibly pass without R1a/M1b (purely
    // input-error policy cases or post-none cases).
    for entry in &all_entries {
        if merged.contains(&entry.case) {
            continue;
        }
        let dir = fixtures_dir.join(&entry.case);
        if !dir.is_dir() {
            continue;
        }
        if let Ok(res) = run_case(&dir)
            && res.passed
        {
            unassigned_passing.push((entry.case.clone(), entry.packages.clone()));
        }
    }
    if !unassigned_passing.is_empty() {
        eprintln!("NOTE: unassigned cases passing on M4-M1a branch:");
        for (c, pkgs) in &unassigned_passing {
            eprintln!("  - {c} (assigned to {pkgs:?})");
        }
    }
}

// ---------------------------------------------------------------------------
// WP-193 FR1: W1–W4, SF2 (M12), and adversarial variant probes (non-zz)

/// Verifies that every `.cpp` TU in `post_files` compiles cleanly under
/// `clang++-19 -std=c++20 -fsyntax-only` (when `clang++-19` is available).
fn assert_post_compiles_cxx20(tag: &str, post_files: &BTreeMap<String, Vec<u8>>) {
    let pairs: Vec<(&str, &[u8])> =
        post_files.iter().map(|(k, v)| (k.as_str(), v.as_slice())).collect();
    let tree = Tree::new(&common::work_root(), tag, &pairs).unwrap();
    let root = tree.root();
    let inc = format!("-I{}", root.display());
    for rel in post_files.keys() {
        if !std::path::Path::new(rel).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("cpp"))
            || rel.starts_with("dep/")
        {
            continue;
        }
        let status = std::process::Command::new("clang++-19")
            .args(["-std=c++20", "-fsyntax-only", &inc])
            .arg(root.join(rel))
            .output();
        let Ok(out) = status else {
            continue;
        };
        assert!(
            out.status.success(),
            "{tag}: clang++-19 rejected post-image {rel}:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn fr1_w1_p08_header_under_two_views_refuses_include_split_and_cures() {
    // W1 (`p08`): `x.h` included at global scope in `a.cpp` and inside `namespace other`
    // in `b.cpp`. `plan_blocks` MUST honour `decision.refusals` (`IncludeSplit`) instead
    // of renaming `x.h` and breaking `b.cpp`!
    let x_h = "namespace legacy {\ninline int f() { return 1; }\n}\n";
    let a_cpp = "#include \"x.h\"\nint ua() { return 0; }\n";
    let b_cpp = "namespace other {\n#include \"x.h\"\n}\nint ub() { return other::legacy::f(); }\n";

    // Round 1: refuses `include_split` at `x.h:1:1` pinning `legacy::f()`, leaves `x.h` untouched.
    let r1 = run_inline_case(
        "p08-round1",
        rule(),
        "",
        &[("x.h", x_h), ("a.cpp", a_cpp), ("b.cpp", b_cpp)],
        &[],
        "refused",
        &["refuse(include_split) x.h:1:1 pin legacy::f()"],
        None,
    )
    .unwrap();
    assert!(r1.passed, "{}", r1.summary());
    assert_eq!(r1.actual_post["x.h"], x_h.as_bytes());
    let set = r1.edit_set.as_ref().unwrap();
    assert_eq!(
        set.refusals.iter().find(|r| r.cause == Cause::SiteRefused).unwrap().reason,
        Reason::IncludeSplit
    );
    assert_eq!(set.pins.len(), 1);
    assert_eq!(set.pins[0].pins.len(), 1);

    // Round 2: pinning `legacy::f()` cures the refusal; post-image compiles under clang++-19!
    let r2 = run_inline_case(
        "p08-round2",
        rule(),
        "stay legacy::f()\n",
        &[("x.h", x_h), ("a.cpp", a_cpp), ("b.cpp", b_cpp)],
        &[],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r2.passed, "{}", r2.summary());
    assert_post_compiles_cxx20("p08-r2-cxx20", &r2.actual_post);
}

#[test]
fn fr1_w1_variants_two_views_stayers_and_nested_mover() {
    // Variant A1: header read under two views with all stayers -> kept untouched, compiles.
    let x_h = "namespace legacy {\ninline int s() { return 1; }\n}\n";
    let a_cpp = "#include \"x.h\"\nint ua() { return legacy::s(); }\n";
    let b_cpp = "namespace other {\n#include \"x.h\"\n}\nint ub() { return other::legacy::s(); }\n";
    let r_a1 = run_inline_case(
        "var-a1-two-views-stayers",
        rule(),
        "stay legacy::s()\n",
        &[("x.h", x_h), ("a.cpp", a_cpp), ("b.cpp", b_cpp)],
        &[],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_a1.passed, "{}", r_a1.summary());
    assert_post_compiles_cxx20("var-a1-cxx20", &r_a1.actual_post);

    // Variant A2: header read under two views where mover sits inside nested `namespace sub`.
    let x_h2 = "namespace legacy {\nnamespace sub {\ninline int f() { return 1; }\n}\n}\n";
    let a_cpp2 = "#include \"x.h\"\nint ua() { return 0; }\n";
    let b_cpp2 =
        "namespace other {\n#include \"x.h\"\n}\nint ub() { return other::legacy::sub::f(); }\n";
    let r_a2_1 = run_inline_case(
        "var-a2-two-views-nested-r1",
        rule(),
        "",
        &[("x.h", x_h2), ("a.cpp", a_cpp2), ("b.cpp", b_cpp2)],
        &[],
        "refused",
        &["refuse(include_split) x.h:1:1 pin legacy::sub::f()"],
        None,
    )
    .unwrap();
    assert!(r_a2_1.passed, "{}", r_a2_1.summary());

    let r_a2_2 = run_inline_case(
        "var-a2-two-views-nested-r2",
        rule(),
        "stay legacy::sub::f()\n",
        &[("x.h", x_h2), ("a.cpp", a_cpp2), ("b.cpp", b_cpp2)],
        &[],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_a2_2.passed, "{}", r_a2_2.summary());
    assert_post_compiles_cxx20("var-a2-cxx20", &r_a2_2.actual_post);
}

#[test]
fn fr1_w3_p09c_and_variants_unrecorded_split_root_never_skips_silently() {
    // W3 (`p09c`): root opening's closing brace is in `close.h`, mover only inside nested
    // `namespace sub`. Must refuse `include_split` pinning `legacy::sub::m()`, NEVER skip!
    let a = "namespace legacy {\nnamespace sub {\ninline int m() { return 1; }\n}\n#include \"close.h\"\nint after() { return 0; }\n";
    let r1 = run_inline_case(
        "p09c-round1",
        rule(),
        "",
        &[("close.h", "}\n"), ("a.cpp", a)],
        &[],
        "refused",
        &["refuse(include_split) a.cpp:1:1 pin legacy::sub::m()"],
        None,
    )
    .unwrap();
    assert!(r1.passed, "{}", r1.summary());
    let set = r1.edit_set.as_ref().unwrap();
    assert_eq!(
        set.refusals.iter().find(|r| r.cause == Cause::SiteRefused).unwrap().reason,
        Reason::IncludeSplit
    );

    // Round 2: pinning `legacy::sub::m()` cures `p09c` cleanly!
    let r2 = run_inline_case(
        "p09c-round2",
        rule(),
        "stay legacy::sub::m()\n",
        &[("close.h", "}\n"), ("a.cpp", a)],
        &[],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r2.passed, "{}", r2.summary());
    assert_post_compiles_cxx20("p09c-r2-cxx20", &r2.actual_post);

    // Variant A3: mirror split — opening brace in `open.h`, nested mover & closing brace in `a.cpp`.
    let open_h = "namespace legacy {\n";
    let a_mirror = "#include \"open.h\"\nnamespace sub {\ninline int m() { return 1; }\n}\n}\n";
    let r_a3 = run_inline_case(
        "var-a3-open-in-header",
        rule(),
        "",
        &[("open.h", open_h), ("a.cpp", a_mirror)],
        &[],
        "refused",
        &["refuse(include_split) open.h:1:1 pin legacy::sub::m()"],
        None,
    )
    .unwrap();
    assert!(r_a3.passed, "{}", r_a3.summary());

    // Variant A4: `p09c` with BOTH a stayer and a mover in nested `sub` -> pins ONLY the mover!
    let a_mixed = "namespace legacy {\nnamespace sub {\ninline int s() { return 0; }\ninline int m() { return 1; }\n}\n#include \"close.h\"\n";
    let r_a4 = run_inline_case(
        "var-a4-split-mixed",
        rule(),
        "stay legacy::sub::s()\n",
        &[("close.h", "}\n"), ("a.cpp", a_mixed)],
        &[],
        "refused",
        &["refuse(include_split) a.cpp:1:1 pin legacy::sub::m()"],
        None,
    )
    .unwrap();
    assert!(r_a4.passed, "{}", r_a4.summary());
}

#[test]
#[allow(clippy::too_many_lines, reason = "p04b plus adversarial grammar/piece variants B1-B7")]
fn fr1_w2_p04b_and_variants_multi_component_to_grammar_and_structured_pieces() {
    let multi_rule = MigrateRule::parse("legacy", "acme::v2").unwrap();

    // W2 (`p04b`): `inline namespace legacy` and `namespace [[deprecated]] legacy` with
    // `--to acme::v2` MUST both be refused with `nested_opening`. WB3 (FR2): the pin set
    // is the block's movers (`09` §11.3), named as `stay` names them (N-B1).
    let a_p04b = concat!(
        "inline namespace legacy {\n",
        "inline int f() { return 1; }\n",
        "}\n",
        "namespace [[deprecated]] legacy {\n",
        "inline int g() { return 2; }\n",
        "}\n",
    );
    let r_p04b = run_inline_case(
        "p04b-inline-attr-multi-to",
        multi_rule.clone(),
        "",
        &[("a.cpp", a_p04b)],
        &[],
        "refused",
        &[
            // WP-193 fix round 7: the attributed opening is outside `opening_inline`'s
            // whitelist, so every opening of the root also refuses `inline_mismatch`
            // with the same pins (an over-refusal until Kiln's written-inline bit).
            "refuse(inline_mismatch) a.cpp:1:1 pin legacy::f()",
            "refuse(inline_mismatch) a.cpp:4:1 pin legacy::g()",
            "refuse(nested_opening) a.cpp:1:1 pin legacy::f()",
            "refuse(nested_opening) a.cpp:4:1 pin legacy::g()",
        ],
        None,
    )
    .unwrap();
    assert!(r_p04b.passed, "{}", r_p04b.summary());
    let set = r_p04b.edit_set.as_ref().unwrap();
    assert_eq!(set.pins.len(), 2);
    assert!(set.pins.iter().all(|p| p.pins.len() == 1), "WB3: nested_opening pins the movers");
    // Round 2: staying the pins cures both openings; nothing is edited.
    let r_p04b2 = run_inline_case(
        "p04b-inline-attr-multi-to-r2",
        multi_rule.clone(),
        "stay legacy::f()\nstay legacy::g()\n",
        &[("a.cpp", a_p04b)],
        &[],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_p04b2.passed, "{}", r_p04b2.summary());
    assert_post_compiles_cxx20("p04b-r2-cxx20", &r_p04b2.actual_post);

    // Variant B1: valid multi-component `--to acme::v2` openings — plain, nested form,
    // nested `::inline detail`, and `#pragma GCC visibility` (not a written header attribute) —
    // MUST all rename using structured pieces `[Identifier("acme"), Literal("::"), Identifier("v2")]`
    // and compile cleanly under `clang++-19 -std=c++20`!
    let a_b1 = concat!(
        "namespace legacy {\ninline int f() { return 1; }\n}\n",
        "namespace legacy::detail {\ninline int g() { return 2; }\n}\n",
        "namespace legacy::inline v1 {\ninline int h() { return 3; }\n}\n",
        "#pragma GCC visibility push(default)\n",
        "namespace legacy {\ninline int p() { return 4; }\n}\n",
        "#pragma GCC visibility pop\n",
    );
    let post_b1 = concat!(
        "namespace acme::v2 {\ninline int f() { return 1; }\n}\n",
        "namespace acme::v2::detail {\ninline int g() { return 2; }\n}\n",
        "namespace acme::v2::inline v1 {\ninline int h() { return 3; }\n}\n",
        "#pragma GCC visibility push(default)\n",
        "namespace acme::v2 {\ninline int p() { return 4; }\n}\n",
        "#pragma GCC visibility pop\n",
    );
    let r_b1 = run_inline_case(
        "var-b1-multi-to-valid",
        multi_rule.clone(),
        "",
        &[("a.cpp", a_b1)],
        &[("a.cpp", post_b1)],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_b1.passed, "{}", r_b1.summary());
    let set_b1 = r_b1.edit_set.as_ref().unwrap();
    assert_eq!(set_b1.edits.len(), 4);
    let expected_pieces = vec![
        Piece::Identifier { text: b"acme".to_vec(), key: None },
        Piece::Literal(b"::".to_vec()),
        Piece::Identifier { text: b"v2".to_vec(), key: None },
    ];
    for e in &set_b1.edits {
        assert_eq!(e.pieces, expected_pieces, "must use structured name pieces, not join(\"::\")");
    }
    assert_post_compiles_cxx20("var-b1-cxx20", &r_b1.actual_post);

    // Variant B2: empty `[[]]` attribute and GNU `__attribute__((visibility("default")))`
    // are both rejected by clang on nested namespace definitions -> must refuse `nested_opening`!
    let a_b2 = concat!(
        "namespace [[]] legacy {\ninline int f() { return 1; }\n}\n",
        "namespace legacy __attribute__((visibility(\"default\"))) {\ninline int g() { return 2; }\n}\n",
    );
    let r_b2 = run_inline_case(
        "var-b2-empty-and-gnu-attr",
        multi_rule.clone(),
        "",
        &[("a.cpp", a_b2)],
        &[],
        "refused",
        &[
            // WP-193 fix round 7: `[[]]` is outside `opening_inline`'s whitelist.
            "refuse(inline_mismatch) a.cpp:1:1 pin legacy::f()",
            "refuse(inline_mismatch) a.cpp:4:1 pin legacy::g()",
            "refuse(nested_opening) a.cpp:1:1 pin legacy::f()",
            "refuse(nested_opening) a.cpp:4:1 pin legacy::g()",
        ],
        None,
    )
    .unwrap();
    assert!(r_b2.passed, "{}", r_b2.summary());

    // Variant B3: macro-expanded `inline` and macro-expanded `[[deprecated]]` -> must refuse!
    let a_b3 = concat!(
        "#define INL inline\n",
        "#define DEPR [[deprecated]]\n",
        "INL namespace legacy {\ninline int f() { return 1; }\n}\n",
        "namespace DEPR legacy {\ninline int g() { return 2; }\n}\n",
    );
    let r_b3 = run_inline_case(
        "var-b3-macro-inline-attr",
        multi_rule.clone(),
        "",
        &[("a.cpp", a_b3)],
        &[],
        "refused",
        &[
            // WP-193 fix round 7: `INL` and `DEPR` are outside `opening_inline`'s whitelist.
            "refuse(inline_mismatch) a.cpp:3:1 pin legacy::f()",
            "refuse(inline_mismatch) a.cpp:6:1 pin legacy::g()",
            "refuse(nested_opening) a.cpp:3:1 pin legacy::f()",
            "refuse(nested_opening) a.cpp:6:1 pin legacy::g()",
        ],
        None,
    )
    .unwrap();
    assert!(r_b3.passed, "{}", r_b3.summary());

    // Variant B4: `--from outer::legacy --to outer::acme::v2` on `namespace outer::inline legacy {`
    // must refuse `nested_opening` (replacing `legacy` with `acme::v2` would make `acme` inline!).
    let r_b4 = run_inline_case(
        "var-b4-nested-inline-root",
        MigrateRule::parse("outer::legacy", "outer::acme::v2").unwrap(),
        "",
        &[("a.cpp", "namespace outer::inline legacy {\ninline int f() { return 1; }\n}\n")],
        &[],
        "refused",
        &["refuse(nested_opening) a.cpp:1:1 pin outer::f()"],
        None,
    )
    .unwrap();
    assert!(r_b4.passed, "{}", r_b4.summary());

    // Variant B5: `inline namespace legacy` with ONLY stayers under `--to acme::v2` -> kept,
    // no refusal, compiles cleanly!
    let a_b5 = "inline namespace legacy {\ninline int s() { return 0; }\n}\n";
    let r_b5 = run_inline_case(
        "var-b5-inline-all-stayers",
        multi_rule.clone(),
        "stay legacy::s()\n",
        &[("a.cpp", a_b5)],
        &[],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_b5.passed, "{}", r_b5.summary());
    assert_post_compiles_cxx20("var-b5-cxx20", &r_b5.actual_post);

    // Variant B6: 3-component `--to a::b::c` builds 5 structured pieces and compiles!
    let r_b6 = run_inline_case(
        "var-b6-three-components",
        MigrateRule::parse("legacy", "a::b::c").unwrap(),
        "",
        &[("a.cpp", "namespace legacy {\ninline int f() { return 1; }\n}\n")],
        &[("a.cpp", "namespace a::b::c {\ninline int f() { return 1; }\n}\n")],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_b6.passed, "{}", r_b6.summary());
    assert_eq!(
        r_b6.edit_set.as_ref().unwrap().edits[0].pieces,
        vec![
            Piece::Identifier { text: b"a".to_vec(), key: None },
            Piece::Literal(b"::".to_vec()),
            Piece::Identifier { text: b"b".to_vec(), key: None },
            Piece::Literal(b"::".to_vec()),
            Piece::Identifier { text: b"c".to_vec(), key: None },
        ]
    );
    assert_post_compiles_cxx20("var-b6-cxx20", &r_b6.actual_post);

    // Variant B7: a comment containing `[[deprecated]]` in the header. What it
    // exercises today: the multi-component check does not read the comment as an
    // attribute, so the refusal set is exactly `inline_mismatch`, with no
    // `nested_opening`. A comment is outside `opening_inline`'s whitelist (WP-193
    // fix round 7), so the block refuses `inline_mismatch`, an over-refusal until
    // Kiln's written-inline bit lands. The comment-preserving rename and its compile
    // are not exercised until then (re-check h's note on `var-b7`); with the bit,
    // this case goes back to asserting them.
    let r_b7 = run_inline_case(
        "var-b7-comment-not-attr",
        multi_rule,
        "",
        &[("a.cpp", "namespace /* [[deprecated]] */ legacy {\ninline int f() { return 1; }\n}\n")],
        &[],
        "refused",
        &["refuse(inline_mismatch) a.cpp:1:1 pin legacy::f()"],
        None,
    )
    .unwrap();
    assert!(r_b7.passed, "{}", r_b7.summary());
}

#[test]
#[allow(clippy::too_many_lines, reason = "p18, p11c, p20c, p06b plus Class C variants C1-C2")]
fn fr1_w4_p18_p11c_p20c_p06b_and_variants_empty_local_movers_keep_and_converge() {
    let dep_n = "#pragma once\n#define NSNAME legacy\n";

    // W4 (`p18`): read-only `#define NSNAME legacy` with `#ifdef A` across two configs.
    // Round 1: `-DA` sees no local movers -> writes `keep`; default config sees `m()` ->
    // writes `refuse(macro_body) h.h:3:11 pin legacy::m()`. Refuse wins with pin `{m}`!
    // Round 2: with `stay legacy::m()`, BOTH configs write `keep` -> converges with 0 refusals!
    let h_p18 = concat!(
        "#pragma once\n",
        "#include \"dep/n.h\"\n",
        "namespace NSNAME {\n",
        "#ifdef A\n",
        "inline int s() { return 0; }\n",
        "#else\n",
        "inline int m() { return 1; }\n",
        "#endif\n",
        "}\n",
    );
    let obs_p18: &[(&str, &[&str])] = &[("a.cpp", &["-DA"]), ("a.cpp", &[])];
    let r_p18_1 = run_inline_case(
        "p18-round1",
        rule(),
        "stay legacy::s()\n",
        &[("dep/n.h", dep_n), ("h.h", h_p18), ("a.cpp", "#include \"h.h\"\n")],
        &[],
        "refused",
        &["refuse(macro_body) h.h:3:11 pin legacy::m()"],
        Some(obs_p18),
    )
    .unwrap();
    assert!(r_p18_1.passed, "{}", r_p18_1.summary());

    let r_p18_2 = run_inline_case(
        "p18-round2",
        rule(),
        "stay legacy::s()\nstay legacy::m()\n",
        &[("dep/n.h", dep_n), ("h.h", h_p18), ("a.cpp", "#include \"h.h\"\n")],
        &[],
        "verified",
        &[],
        Some(obs_p18),
    )
    .unwrap();
    assert!(r_p18_2.passed, "{}", r_p18_2.summary());
    assert_post_compiles_cxx20("p18-r2-cxx20", &r_p18_2.actual_post);

    // W4 (`p11c`): single observer with unobserved `#ifdef NEVER` skipped group.
    // Round 1 refuses pinning `m()`; Round 2 with `stay legacy::m()` converges!
    let a_p11c = concat!(
        "#include \"dep/n.h\"\n",
        "namespace NSNAME {\n",
        "inline int m() { return 1; }\n",
        "#ifdef NEVER\n",
        "inline int n() { return 2; }\n",
        "#endif\n",
        "}\n",
    );
    let r_p11c_1 = run_inline_case(
        "p11c-round1",
        rule(),
        "",
        &[("dep/n.h", dep_n), ("a.cpp", a_p11c)],
        &[],
        "refused",
        &["refuse(macro_body) a.cpp:2:11 pin legacy::m()"],
        None,
    )
    .unwrap();
    assert!(r_p11c_1.passed, "{}", r_p11c_1.summary());

    let r_p11c_2 = run_inline_case(
        "p11c-round2",
        rule(),
        "stay legacy::m()\n",
        &[("dep/n.h", dep_n), ("a.cpp", a_p11c)],
        &[],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_p11c_2.passed, "{}", r_p11c_2.summary());

    // W4 (`p20c`): trailing `#ifdef A` skipped group with `stay legacy::m()` -> converges at once!
    let h_p20c = concat!(
        "#pragma once\n",
        "#include \"dep/n.h\"\n",
        "namespace NSNAME {\n",
        "inline int m() { return 1; }\n",
        "#ifdef A\n",
        "inline int s() { return 0; }\n",
        "#endif\n",
        "}\n",
    );
    let r_p20c = run_inline_case(
        "p20c-skip-trailing-stay-m",
        rule(),
        "stay legacy::m()\n",
        &[("dep/n.h", dep_n), ("h.h", h_p20c), ("a.cpp", "#include \"h.h\"\n")],
        &[],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_p20c.passed, "{}", r_p20c.summary());

    // `p06b`: read-only `#define NSNAME legacy` without macro braces (kills mutant M10!).
    let src_readonly_define =
        "#include \"dep/n.h\"\nnamespace NSNAME {\ninline int m() { return 1; }\n}\n";
    let res_readonly_define = run_inline_case(
        "p06b-readonly-define-name",
        rule(),
        "",
        &[("dep/n.h", dep_n), ("a.cpp", src_readonly_define)],
        &[],
        "refused",
        &["refuse(macro_body) a.cpp:2:11 pin legacy::m()"],
        None,
    )
    .unwrap();
    assert!(res_readonly_define.passed, "{}", res_readonly_define.summary());

    // Variant C1: Tier-1 `crossing` (`#define NS_SUB(N) namespace N::sub`, `NS_SUB(legacy) {`)
    // with skipped group converges on round 2 when `m()` is pinned!
    let a_c1 = concat!(
        "#define NS_SUB(N) namespace N::sub\n",
        "NS_SUB(legacy) {\n",
        "inline int m() { return 1; }\n",
        "#ifdef NEVER\n",
        "inline int n() { return 2; }\n",
        "#endif\n",
        "}\n",
    );
    let r_c1_1 = run_inline_case(
        "var-c1-crossing-skip-r1",
        rule(),
        "",
        &[("a.cpp", a_c1)],
        &[],
        "refused",
        // WP-193 fix round 7: an opening whose name is a macro argument is outside
        // `opening_inline`'s whitelist and refuses `inline_mismatch` (an over-refusal
        // until Kiln's written-inline bit lands; then `crossing` again), same pins.
        &["refuse(inline_mismatch) a.cpp:2:1 pin legacy::sub::m()"],
        None,
    )
    .unwrap();
    assert!(r_c1_1.passed, "{}", r_c1_1.summary());

    let r_c1_2 = run_inline_case(
        "var-c1-crossing-skip-r2",
        rule(),
        "stay legacy::sub::m()\n",
        &[("a.cpp", a_c1)],
        &[],
        "verified",
        &[],
        None,
    )
    .unwrap();
    assert!(r_c1_2.passed, "{}", r_c1_2.summary());

    // Variant C2: two observers with disjoint movers `m1()` / `m2()` under read-only `#define`.
    // Round 1 unions pins `{m1, m2}`; Round 2 with `stay m1` only pins `{m2}` (observer `-DA`
    // writes `keep` rather than `pin none`, so `m2` is NOT absorbed!); Round 3 converges!
    let h_c2 = concat!(
        "#pragma once\n",
        "#include \"dep/n.h\"\n",
        "namespace NSNAME {\n",
        "#ifdef A\n",
        "inline int m1() { return 1; }\n",
        "#else\n",
        "inline int m2() { return 2; }\n",
        "#endif\n",
        "}\n",
    );
    let r_c2_1 = run_inline_case(
        "var-c2-disjoint-r1",
        rule(),
        "",
        &[("dep/n.h", dep_n), ("h.h", h_c2), ("a.cpp", "#include \"h.h\"\n")],
        &[],
        "refused",
        &["refuse(macro_body) h.h:3:11 pin legacy::m1(), legacy::m2()"],
        Some(obs_p18),
    )
    .unwrap();
    assert!(r_c2_1.passed, "{}", r_c2_1.summary());

    let r_c2_2 = run_inline_case(
        "var-c2-disjoint-r2",
        rule(),
        "stay legacy::m1()\n",
        &[("dep/n.h", dep_n), ("h.h", h_c2), ("a.cpp", "#include \"h.h\"\n")],
        &[],
        "refused",
        &["refuse(macro_body) h.h:3:11 pin legacy::m2()"],
        Some(obs_p18),
    )
    .unwrap();
    assert!(r_c2_2.passed, "{}", r_c2_2.summary());

    let r_c2_3 = run_inline_case(
        "var-c2-disjoint-r3",
        rule(),
        "stay legacy::m1()\nstay legacy::m2()\n",
        &[("dep/n.h", dep_n), ("h.h", h_c2), ("a.cpp", "#include \"h.h\"\n")],
        &[],
        "verified",
        &[],
        Some(obs_p18),
    )
    .unwrap();
    assert!(r_c2_3.passed, "{}", r_c2_3.summary());
}

#[test]
fn fr1_sf2_p19_refused_block_pins_nested_namespace_movers() {
    // SF2 (`p19`): a refused opening whose movers sit ONLY inside a nested namespace
    // MUST still collect and pin `legacy::sub::m()` (kills reviewer mutant M12!).
    // 1. Exact `p19` (`OPEN(legacy)`): with WP-175 FR9, owned macro `OPEN` is no longer
    //    N3-refused by fold, so `plan_blocks` refuses `crossing` pinning `legacy::sub::m()`.
    let a = "#define OPEN(N) namespace N {\nOPEN(legacy)\nnamespace sub {\ninline int m() { return 1; }\n}\n}\n";
    let res = run_inline_case(
        "p19-nested-mover-pin",
        rule(),
        "",
        &[("a.cpp", a)],
        &[],
        "refused",
        // WP-193 fix round 7: an opening whose name is a macro argument is outside
        // `opening_inline`'s whitelist and refuses `inline_mismatch` (an over-refusal
        // until Kiln's written-inline bit lands; then `crossing` again), same pins.
        &["refuse(inline_mismatch) a.cpp:2:1 pin legacy::sub::m()"],
        None,
    )
    .unwrap();
    assert!(res.passed, "{}", res.summary());
    let set = res.edit_set.as_ref().unwrap();
    assert_eq!(set.pins.len(), 1);
    assert_eq!(set.pins[0].pins.len(), 1);

    // 2. Read-only `#define NSNAME legacy` with file `{` and mover only inside nested
    //    `namespace sub`: exercises `collect_block_movers` directly (kills reviewer mutant M12!).
    let dep_n = "#pragma once\n#define NSNAME legacy\n";
    let a_nested = "#include \"dep/n.h\"\nnamespace NSNAME {\nnamespace sub {\ninline int m() { return 1; }\n}\n}\n";
    let res_nested = run_inline_case(
        "p19-readonly-nested-mover-pin",
        rule(),
        "",
        &[("dep/n.h", dep_n), ("a.cpp", a_nested)],
        &[],
        "refused",
        &["refuse(macro_body) a.cpp:2:11 pin legacy::sub::m()"],
        None,
    )
    .unwrap();
    assert!(res_nested.passed, "{}", res_nested.summary());
    let set_nested = res_nested.edit_set.as_ref().unwrap();
    assert_eq!(set_nested.pins.len(), 1);
    assert_eq!(set_nested.pins[0].pins.len(), 1);
}

#[test]
fn fr1_m11_two_configs_mover_only_in_one_config_agrees() {
    // Kills reviewer mutant M11 ("rename keyed on local mover_keys instead of basis"):
    // `a.h` has a mover only under `-DCFG` and no local movers without `-DCFG`.
    // Both observers MUST follow the basis disposition (`AllMovers` -> `replace`),
    // never contesting the header with a local `keep` vote!
    let a_h =
        "#pragma once\nnamespace legacy {\n#ifdef CFG\ninline int m() { return 1; }\n#endif\n}\n";
    let post_h =
        "#pragma once\nnamespace acme {\n#ifdef CFG\ninline int m() { return 1; }\n#endif\n}\n";
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-DCFG"]), ("a.cpp", &[])];
    let res = run_inline_case(
        "m11-two-configs-agree",
        rule(),
        "",
        &[("a.h", a_h), ("a.cpp", "#include \"a.h\"\nint use() { return 0; }\n")],
        &[("a.h", post_h)],
        "verified",
        &[],
        Some(obs),
    )
    .unwrap();
    assert!(res.passed, "{}", res.summary());
    let set = res.edit_set.as_ref().unwrap();
    assert_eq!(set.edits.len(), 1);
    assert_eq!(set.edits[0].observers, 2);
    assert_post_compiles_cxx20("m11-cxx20", &res.actual_post);
}
