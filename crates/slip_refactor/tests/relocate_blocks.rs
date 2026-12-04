//! WP-193 (M4-M1a): moving declarations — block dispositions and renames,
//! pin sets, and the in-process case driver (`docs/wp/WP-193.md`,
//! `docs/design/09-namespace-migration.md` §5.1, §5.2, §5.5, §8, §9.1–§9.3,
//! §11.2, §11.3, §17.4).

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::migrate_driver::{
    BurnTicks, CaseResult, cases_assigned_to_merged, cases_for_package, migrate_fixtures_dir,
    parse_index, run_case, run_case_burning, run_inline_case,
};
use slip_kiln::ParseOptions;
use slip_kiln::kiln::source::FileId;
use slip_kiln::sites::Sites;
use slip_kiln::tree::Tree;
use slip_model::edits::{Piece, Reason};
use slip_model::editset::{Cause, SetState};
use slip_model::hash::content_digest;
use slip_model::migrate::{
    FACT_KIND_OWNERSHIP, MigrateRule, OwnershipFact, Policy, consult_block_key, consult_stay_key,
};
use slip_model::transform::Ownership;
use slip_model::{Digest, Phase};
use slip_reduce::Shards;
use slip_reduce::fold::{
    BlobStore, Derived, FileSource, FoldOptions, Wraps, fold, observers_to_remap,
};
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
    let folded = fold(
        &TestShards(r0),
        &store,
        &mem_files,
        &mut FoldOptions::new(rule(), ownership.clone(), Wraps::Unwired, Derived::Unwired),
    )
    .unwrap();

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
    // SF5 until WP-252: M3's rename half renamed a mixed block's header to `acme` with the
    // stayer unwrapped (the stayer's wrap belongs to WP-194), a post-image placing
    // `legacy::stayer()` in `acme`; this test pinned it `xfail`. From WP-252 (design 195-Ka
    // §2.2, rule H-F) production folds `Unwired`, where no stayer is covered: the `Mixed`
    // root refuses `stay_not_honoured` at its extent, pinning its subtree movers, and the
    // map renames nothing. The rename half is reachable again only under `Wired` (K6a).
    let res = run_inline_case(
        "mixed-header-renamed",
        rule(),
        "stay legacy::stayer()",
        &[(
            "a.cpp",
            "namespace legacy {\nint stayer() { return 1; }\nint mover() { return 2; }\n}\n",
        )],
        &[],
        "refused",
        &["refuse(stay_not_honoured) a.cpp:1:1 pin legacy::mover()"],
        None,
    )
    .unwrap();
    assert!(res.passed, "{}", res.summary());
    let set = res.edit_set.as_ref().unwrap();
    assert_eq!(set.state, SetState::Refused);
    let site_refusals: Vec<_> =
        set.refusals.iter().filter(|r| r.cause == Cause::SiteRefused).collect();
    assert_eq!(site_refusals.len(), 1, "{:?}", set.refusals);
    assert_eq!(site_refusals[0].reason, Reason::StayNotHonoured);
    assert_eq!(set.pins.len(), 1);
    assert_eq!(set.pins[0].reasons, vec![Reason::StayNotHonoured]);
    assert!(
        set.edits
            .iter()
            .all(|e| e.pieces.iter().all(
                |p| !matches!(p, Piece::Identifier { text, .. } if text.as_slice() == b"acme")
            )),
        "a refused root is never renamed: {:?}",
        set.edits
    );
    // Pins are the movers only, never the stayer (kills N5).
    assert_eq!(set.pins.len(), 1);
    let pin_names: BTreeSet<&str> = set.pins[0]
        .pins
        .iter()
        .map(|k| set.subjects.iter().find(|s| s.id == *k).unwrap().display.as_str())
        .collect();
    assert_eq!(pin_names, BTreeSet::from(["legacy::mover()"]));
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
fn move_owned_macro_block_name_refuses_until_token_uses() {
    // 09 §9.3 row 1: `#define NSNAME legacy` in an owned file voted at the body with
    // `tiers::T2` until WP-193 package K3. I-b (design revisit §4): a macro body token
    // is renamed only once Kiln records its uses (ledger row 49, `kiln/token-uses`), so
    // every such opening refuses `macro_body` at its root, pinning its movers.
    // 1. Unanimous movers across two expansions: each opening refuses, nothing edited.
    let res_unanimous = run_inline_case(
        "owned-macro-unanimous",
        rule(),
        "",
        &[
            ("ns.h", "#pragma once\n#define NSNAME legacy\n"),
            ("a.cpp", "#include \"ns.h\"\nnamespace NSNAME {\nint m1() { return 1; }\n}\n"),
            ("b.cpp", "#include \"ns.h\"\nnamespace NSNAME {\nint m2() { return 2; }\n}\n"),
        ],
        &[],
        "refused",
        &[
            "refuse(macro_body) a.cpp:2:1 pin legacy::m1()",
            "refuse(macro_body) b.cpp:2:1 pin legacy::m2()",
        ],
        None,
    )
    .unwrap();
    assert!(res_unanimous.passed, "{}", res_unanimous.summary());
    let set = res_unanimous.edit_set.as_ref().unwrap();
    assert!(set.edits.is_empty(), "no edit in the macro body: {:?}", set.edits);

    // 2. One expansion is AllMovers and another AllStayers: until K3 the body site was
    //    `contested` (`ns.h:2:16`); from K3 the movers' opening refuses `macro_body` at
    //    its root, pinning the mover, and the stayers' opening keeps.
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
        &["refuse(macro_body) a.cpp:2:1 pin legacy::m1()"],
        None,
    )
    .unwrap();
    assert!(res_contested.passed, "{}", res_contested.summary());
    let set_c = res_contested.edit_set.as_ref().unwrap();
    assert_eq!(set_c.state, SetState::Refused);
    assert!(
        set_c
            .refusals
            .iter()
            .filter(|r| r.cause == Cause::SiteRefused)
            .all(|r| r.reason == Reason::MacroBody),
        "{:?}",
        set_c.refusals
    );

    // 3. p05 & p05b (owned BEGIN_NS macro that also supplies `{`): from WP-175 FR9
    //    (`052bd2dff`) to WP-193 K3, `p05` renamed `BEGIN_NS` to `acme` (`tiers::T2`)
    //    and `p05b` refused `contested` at `ns.h:2:28`. From K3 (I-b, the fold's
    //    `owned_movers` exemption deleted) each movers' opening refuses `macro_body`.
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
        &[],
        "refused",
        &[
            "refuse(macro_body) a.cpp:2:1 pin legacy::m1()",
            "refuse(macro_body) a.cpp:5:1 pin legacy::m2()",
        ],
        None,
    )
    .unwrap();
    assert!(res_p05.passed, "p05 refuses until token uses (K3 I-b): {}", res_p05.summary());
    assert!(res_p05.edit_set.as_ref().unwrap().edits.is_empty());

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
        &["refuse(macro_body) a.cpp:2:1 pin legacy::m1()"],
        None,
    )
    .unwrap();
    assert!(res_p05b.passed, "p05b refuses until token uses (K3 I-b): {}", res_p05b.summary());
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
        // WP-252 (rule H-F, `Unwired`): the `Mixed` root also refuses `stay_not_honoured`,
        // with the same pins (its subtree movers).
        &[
            "refuse(macro_body) a.cpp:2:1 pin legacy::m1(), legacy::m2()",
            "refuse(stay_not_honoured) a.cpp:2:1 pin legacy::m1(), legacy::m2()",
        ],
        None,
    )
    .unwrap();
    assert!(res.passed, "{}", res.summary());
    let set = res.edit_set.as_ref().unwrap();
    assert_eq!(set.state, SetState::Refused);
    let site_refusals: Vec<_> =
        set.refusals.iter().filter(|r| r.cause == Cause::SiteRefused).collect();
    // One refusal per site (the first reason); the site's pin entry says both (WP-252).
    assert_eq!(site_refusals.len(), 1);
    assert_eq!(site_refusals[0].reason, Reason::MacroBody);
    assert_eq!(set.pins.len(), 1);
    assert_eq!(set.pins[0].reasons, vec![Reason::MacroBody, Reason::StayNotHonoured]);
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
        // WP-193 fix rounds 7 to 9 refused this `inline_mismatch` (the opening was
        // outside `opening_inline`'s whitelist); package K1 refused `crossing` again.
        // From package K3 the fold refuses first, `macro_body` (`kiln/token-uses`):
        // the name is a macro argument or the braces an owned macro's, same pins.
        // WP-252 (rule H-F, `Unwired`): beside it, `stay_not_honoured`, same pins.
        &[
            "refuse(macro_body) a.cpp:2:1 pin legacy::sub::mover()",
            "refuse(stay_not_honoured) a.cpp:2:1 pin legacy::sub::mover()",
        ],
        None,
    )
    .unwrap();
    assert!(res.passed, "{}", res.summary());
    let set = res.edit_set.as_ref().unwrap();
    assert_eq!(set.refusals[0].reason, Reason::MacroBody);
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
    let mut opts0 = FoldOptions::new(rule(), ownership.clone(), Wraps::Unwired, Derived::Unwired);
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
    let mut opts1 = FoldOptions::new(rule(), ownership.clone(), Wraps::Unwired, Derived::Unwired);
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

struct DriverTotals {
    thread_cpu_ticks: Option<u64>,
    cases: u64,
    parse_runs: u64,
    extract_work: u64,
    fold_work: slip_reduce::fold::FoldWork,
    verify_basis_observers: u64,
    reduce_bytes: u64,
    applied_files: u64,
}

/// Whole-driver load-independent cost guard (WP-229 FR1/FR2, WP-235 MF-3):
/// 1. Deterministic pipeline counters bound parse rounds, extract work,
///    `FoldWork` (`shard_opens`, `blob_decodes`, `row_visits` across `fold`
///    and `verify_basis`), round-1 observers verified by `verify_basis`,
///    reduced EDTS bytes, and applied overlay files.
/// 2. Thread-self on-CPU backstop (`/proc/thread-self/stat` summed across the
///    driver's own coordinator and worker threads and the Kiln front-end
///    thread each parse calls back on, never `/proc/self/stat`): `< 1_000`
///    ticks (10 s CPU at 100 Hz; 4 ticks measured over the 18 parses, so a
///    250x margin, immune to both host preemption and sibling test threads).
///    [`driver_cpu_backstop_counts_the_front_end_thread`] shows it sees the
///    front-end thread (WP-235 FR2 MF-1).
fn assert_driver_cost_budget(t: &DriverTotals) {
    eprintln!(
        "driver over M4-M1a cases: thread_cpu_ticks={:?}, parse_runs={}, extract_work={}, \
         fold_work={:?}, verify_basis_observers={}, reduce_edts_bytes={}, applied_files={}",
        t.thread_cpu_ticks,
        t.parse_runs,
        t.extract_work,
        t.fold_work,
        t.verify_basis_observers,
        t.reduce_bytes,
        t.applied_files
    );
    if let Some(ticks) = t.thread_cpu_ticks {
        assert!(
            ticks < 1_000,
            "driver over M4-M1a cases consumed {ticks} thread-self on-CPU ticks (~{}.{:02}s; CPU budget: < 10s)",
            ticks / 100,
            ticks % 100
        );
    }
    assert!(
        t.parse_runs > 0 && t.parse_runs <= t.cases * 4,
        "driver over M4-M1a cases executed unexpected parse_runs={}",
        t.parse_runs
    );
    assert!(
        t.extract_work > 0 && t.extract_work <= 10_000,
        "driver over M4-M1a cases exceeded deterministic extract_work budget: {}",
        t.extract_work
    );
    assert_eq!(
        t.fold_work.shard_opens, t.parse_runs,
        "fold + verify_basis must open each round-0/1 shard exactly once: \
         shard_opens={}, parse_runs={}",
        t.fold_work.shard_opens, t.parse_runs
    );
    assert!(
        t.fold_work.blob_decodes > 0 && t.fold_work.blob_decodes <= 256,
        "driver over M4-M1a cases exceeded deterministic fold blob_decodes budget: {}",
        t.fold_work.blob_decodes
    );
    assert!(
        t.fold_work.row_visits > 0 && t.fold_work.row_visits <= 2_048,
        "driver over M4-M1a cases exceeded deterministic fold row_visits budget: {}",
        t.fold_work.row_visits
    );
    assert!(
        t.verify_basis_observers >= t.cases && t.verify_basis_observers * 2 == t.parse_runs,
        "verify_basis must verify every observer parsed across round 0/1: \
         verify_basis_observers={}, parse_runs={}, cases={}",
        t.verify_basis_observers,
        t.parse_runs,
        t.cases
    );
    assert!(
        t.reduce_bytes > 0 && t.reduce_bytes <= 65_536,
        "driver over M4-M1a cases produced unexpected reduce_edts_bytes={}",
        t.reduce_bytes
    );
    assert!(
        t.applied_files > 0 && t.applied_files <= 64,
        "driver over M4-M1a cases applied unexpected applied_files={}",
        t.applied_files
    );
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

    let mut passed_cases = Vec::new();
    let mut waiting_r3 = Vec::new();
    let mut total_thread_cpu_ticks: Option<u64> = Some(0);
    let mut total_parse_runs = 0u64;
    let mut total_extract_work = 0u64;
    let mut total_fold_work = slip_reduce::fold::FoldWork::default();
    let mut total_verify_basis_observers = 0u64;
    let mut total_reduce_bytes = 0u64;
    let mut total_applied_files = 0u64;
    for case in &assigned {
        let res = run_case(&fixtures_dir.join(case)).unwrap();
        total_thread_cpu_ticks = match (total_thread_cpu_ticks, res.thread_cpu_ticks) {
            (Some(a), Some(b)) => Some(a.saturating_add(b)),
            _ => None,
        };
        total_parse_runs += res.parse_runs;
        total_extract_work += res.extract_work;
        total_fold_work.shard_opens += res.fold_work.shard_opens;
        total_fold_work.blob_decodes += res.fold_work.blob_decodes;
        total_fold_work.row_visits += res.fold_work.row_visits;
        total_verify_basis_observers += res.verify_basis_observers;
        total_reduce_bytes += res.reduce_edts_bytes;
        total_applied_files += res.applied_files;
        if res.passed {
            passed_cases.push(case.clone());
        } else {
            // Every non-passing M4-M1a case MUST match completely except for R3 qualifiers (WP-195).
            assert_matches_except_r3_qualifiers(&res);
            waiting_r3.push(case.clone());
        }
    }
    assert_driver_cost_budget(&DriverTotals {
        thread_cpu_ticks: total_thread_cpu_ticks,
        cases: assigned.len() as u64,
        parse_runs: total_parse_runs,
        extract_work: total_extract_work,
        fold_work: total_fold_work,
        verify_basis_observers: total_verify_basis_observers,
        reduce_bytes: total_reduce_bytes,
        applied_files: total_applied_files,
    });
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

/// WP-235 FR2 MF-1 & WP-265 SF-2 / N-3 (re-check b's `zz_review-235b_thread`
/// and re-check c's `zz_review-235c_z6` probes, inverted, plus coordinator and
/// worker-thread burns): the driver's CPU backstop sums the coordinator, each
/// spawned worker thread, and both pre-callback and callback work on Kiln's
/// `kiln-front-end` thread. Dropping any one term (Z6 pre-callback, Z6-start
/// callback, Z7 coordinator, Z8 worker) falls below
/// `COORD + (WORKER + PRE + BURN) * parse_runs`.
#[test]
fn driver_cpu_backstop_counts_the_front_end_thread() {
    const COORD: u64 = 40;
    const WORKER: u64 = 30;
    const PRE: u64 = 50;
    const BURN: u64 = 25;
    let res = run_case_burning(
        &migrate_fixtures_dir().join("move-block-renamed"),
        BurnTicks { coord: COORD, worker: WORKER, pre_cb: PRE, cb: BURN },
    )
    .unwrap();
    assert!(res.parse_runs >= 2, "round 0 and round 1 both parse: {}", res.parse_runs);
    let ticks = res.thread_cpu_ticks.expect("/proc/thread-self/stat is readable");
    let min = COORD + (WORKER + PRE + BURN) * res.parse_runs;
    assert!(
        ticks >= min,
        "thread_cpu_ticks {ticks} < {min} ({COORD} coord + ({WORKER} worker + {PRE} pre + {BURN} cb) x {} parses)",
        res.parse_runs
    );
}

/// WP-265 SF-2 Class 2 variant probe (pre-callback burn only):
/// verifies that CPU spent on `kiln-front-end` before the callback begins is
/// counted even when all other burns are zero (kills Z6).
#[test]
fn driver_cpu_backstop_counts_pre_callback_only() {
    const PRE: u64 = 50;
    let res = run_case_burning(
        &migrate_fixtures_dir().join("move-block-renamed"),
        BurnTicks { pre_cb: PRE, ..BurnTicks::default() },
    )
    .unwrap();
    assert!(res.parse_runs >= 2, "round 0 and round 1 both parse: {}", res.parse_runs);
    let ticks = res.thread_cpu_ticks.expect("/proc/thread-self/stat is readable");
    assert!(
        ticks >= PRE * res.parse_runs,
        "thread_cpu_ticks {ticks} misses pre-callback CPU burnt on the front-end thread \
         ({PRE} ticks x {} parses)",
        res.parse_runs
    );
}

/// WP-265 SF-2 Class 2 variant probe (callback burn only):
/// verifies that CPU spent inside the callback is counted even with zero
/// pre-callback burn (kills Z6-start).
#[test]
fn driver_cpu_backstop_counts_callback_only() {
    const BURN: u64 = 25;
    let res = run_case_burning(
        &migrate_fixtures_dir().join("move-block-renamed"),
        BurnTicks { cb: BURN, ..BurnTicks::default() },
    )
    .unwrap();
    assert!(res.parse_runs >= 2, "round 0 and round 1 both parse: {}", res.parse_runs);
    let ticks = res.thread_cpu_ticks.expect("/proc/thread-self/stat is readable");
    assert!(
        ticks >= BURN * res.parse_runs,
        "thread_cpu_ticks {ticks} misses callback CPU burnt on the front-end thread \
         ({BURN} ticks x {} parses)",
        res.parse_runs
    );
}

/// WP-265 N-3 Class 2 variant probe (coordinator burn only):
/// verifies that CPU spent on the coordinator thread is counted (kills Z7).
#[test]
fn driver_cpu_backstop_counts_coordinator_only() {
    const COORD: u64 = 40;
    let res = run_case_burning(
        &migrate_fixtures_dir().join("move-block-renamed"),
        BurnTicks { coord: COORD, ..BurnTicks::default() },
    )
    .unwrap();
    assert!(res.parse_runs >= 2, "round 0 and round 1 both parse: {}", res.parse_runs);
    let ticks = res.thread_cpu_ticks.expect("/proc/thread-self/stat is readable");
    assert!(ticks >= COORD, "thread_cpu_ticks {ticks} misses coordinator CPU ({COORD} ticks)");
}

/// WP-265 N-3 Class 2 variant probe (worker-thread burn only):
/// verifies that CPU spent on each spawned worker thread is counted (kills Z8).
#[test]
fn driver_cpu_backstop_counts_worker_only() {
    const WORKER: u64 = 30;
    let res = run_case_burning(
        &migrate_fixtures_dir().join("move-block-renamed"),
        BurnTicks { worker: WORKER, ..BurnTicks::default() },
    )
    .unwrap();
    assert!(res.parse_runs >= 2, "round 0 and round 1 both parse: {}", res.parse_runs);
    let ticks = res.thread_cpu_ticks.expect("/proc/thread-self/stat is readable");
    assert!(
        ticks >= WORKER * res.parse_runs,
        "thread_cpu_ticks {ticks} misses spawned worker-thread CPU ({WORKER} ticks x {} parses)",
        res.parse_runs
    );
}

// ---------------------------------------------------------------------------
// WP-193 FR1: W1–W4, SF2 (M12), and adversarial variant probes (non-zz)

/// Verifies that every `.cpp` TU in `post_files` compiles cleanly under
/// `clang++-19 -std=c++20 -fsyntax-only` (gate prerequisite, WP-240).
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
        let out = std::process::Command::new("clang++-19")
            .args(["-std=c++20", "-fsyntax-only", &inc])
            .arg(root.join(rel))
            .output()
            .unwrap_or_else(|e| {
                panic!("{tag}: clang++-19 is required (checked by `cargo xtask ci` preflight): {e}")
            });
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
fn fr1_w2_p04b_and_variants_multi_component_to_grammar_and_structured_pieces() {
    // WP-193 package K1: a `--to` that writes more than one component past the
    // parent of `--from` is refused at the rule (`to_tail`, cause
    // `kiln/opening-header`) until Kiln records each opening's header (K-F). The
    // p04b fixture and B1 to B7 of fix round 1 ran `--to acme::v2` (and B4
    // `outer::acme::v2`, B6 `a::b::c`); every one now refuses before any edit.
    let a_p04b = concat!(
        "inline namespace legacy {\ninline int f() { return 1; }\n}\n",
        "namespace [[deprecated]] legacy {\ninline int g() { return 2; }\n}\n",
    );
    let a_b1 = concat!(
        "namespace legacy {\ninline int f() { return 1; }\n}\n",
        "namespace legacy::detail {\ninline int g() { return 2; }\n}\n",
        "namespace legacy::inline v1 {\ninline int h() { return 3; }\n}\n",
    );
    let a_b2 = "namespace [[]] legacy {\ninline int f() { return 1; }\n}\n";
    let a_b3 = "#define INL inline\nINL namespace legacy {\ninline int f() { return 1; }\n}\n";
    let a_b5 = "inline namespace legacy {\ninline int s() { return 0; }\n}\n";
    let a_b7 = "namespace /* [[deprecated]] */ legacy {\ninline int f() { return 1; }\n}\n";
    let cases: &[(&str, &str, &str, &str, &str)] = &[
        ("p04b-inline-attr-multi-to", "legacy", "acme::v2", "", a_p04b),
        ("var-b1-multi-to-valid", "legacy", "acme::v2", "", a_b1),
        ("var-b2-empty-attr", "legacy", "acme::v2", "", a_b2),
        ("var-b3-macro-inline", "legacy", "acme::v2", "", a_b3),
        (
            "var-b4-nested-inline-root",
            "outer::legacy",
            "outer::acme::v2",
            "",
            "namespace outer::inline legacy {\ninline int f() { return 1; }\n}\n",
        ),
        ("var-b5-inline-all-stayers", "legacy", "acme::v2", "stay legacy::s()\n", a_b5),
        (
            "var-b6-three-components",
            "legacy",
            "a::b::c",
            "",
            "namespace legacy {\ninline int f() { return 1; }\n}\n",
        ),
        ("var-b7-comment-multi", "legacy", "acme::v2", "", a_b7),
    ];
    for (tag, from, to, policy, a) in cases {
        let res = run_inline_case(
            tag,
            MigrateRule::parse(from, to).unwrap(),
            policy,
            &[("a.cpp", a)],
            &[],
            "input",
            &[],
            None,
        )
        .unwrap();
        let err = res.fold_error.as_deref().unwrap_or_default();
        assert!(res.passed && err.contains("to_tail"), "{tag}: {}", res.summary());
        assert!(err.contains("kiln/opening-header"), "{tag}: {err}");
    }

    // The single-component rename of the same headers: the rename edits only the
    // name token at Kiln's recorded location, so an attribute or a comment in the
    // header is kept as written (the header lexer of fix rounds 4 to 9 is gone).
    for (tag, a, post) in [
        ("var-b2-single", a_b2, "namespace [[]] acme {\ninline int f() { return 1; }\n}\n"),
        (
            "var-b7-comment-single",
            a_b7,
            "namespace /* [[deprecated]] */ acme {\ninline int f() { return 1; }\n}\n",
        ),
        (
            "var-b1-single",
            a_b1,
            concat!(
                "namespace acme {\ninline int f() { return 1; }\n}\n",
                "namespace acme::detail {\ninline int g() { return 2; }\n}\n",
                "namespace acme::inline v1 {\ninline int h() { return 3; }\n}\n",
            ),
        ),
    ] {
        let res = run_inline_case(
            tag,
            rule(),
            "",
            &[("a.cpp", a)],
            &[("a.cpp", post)],
            "verified",
            &[],
            None,
        )
        .unwrap();
        assert!(res.passed, "{}", res.summary());
        let set = res.edit_set.as_ref().unwrap();
        for e in &set.edits {
            assert_eq!(e.pieces, [Piece::Identifier { text: b"acme".to_vec(), key: None }]);
        }
        assert_post_compiles_cxx20(&format!("{tag}-cxx20"), &res.actual_post);
    }
}

#[test]
#[allow(clippy::too_many_lines, reason = "p18, p11c, p20c, p06b plus Class C variants C1-C2")]
fn fr1_w4_p18_p11c_p20c_p06b_and_variants_empty_local_movers_keep_and_converge() {
    let dep_n = "#pragma once\n#define NSNAME legacy\n";

    // W4 (`p18`): read-only `#define NSNAME legacy` with `#ifdef A` across two configs.
    // Round 1: `-DA` sees no local movers -> writes `keep`; default config sees `m()` ->
    // writes `refuse(macro_body) h.h:3:1 pin legacy::m()` (from WP-193 package K3 the
    // fold's refusal at the root; until then the map's at the name, `h.h:3:11`).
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
        // WP-252 (rule H-F, `Unwired`): the `Mixed` root also refuses `stay_not_honoured`,
        // pinning its subtree movers across both views (the same `m()`).
        &[
            "refuse(macro_body) h.h:3:1 pin legacy::m()",
            "refuse(stay_not_honoured) h.h:3:1 pin legacy::m()",
        ],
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
        &["refuse(macro_body) a.cpp:2:1 pin legacy::m()"],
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
        &["refuse(macro_body) a.cpp:2:1 pin legacy::m()"],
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
        // WP-193 fix rounds 7 to 9 refused this `inline_mismatch` (the opening was
        // outside `opening_inline`'s whitelist); package K1 refused `crossing` again.
        // From package K3 the fold refuses first, `macro_body` (`kiln/token-uses`):
        // the name is a macro argument or the braces an owned macro's, same pins.
        &["refuse(macro_body) a.cpp:2:1 pin legacy::sub::m()"],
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
        &["refuse(macro_body) h.h:3:1 pin legacy::m1(), legacy::m2()"],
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
        // WP-252 H-F: `m1` stays, `m2` moves (across the views): the `Mixed` root also
        // refuses `stay_not_honoured`, same pins.
        &[
            "refuse(macro_body) h.h:3:1 pin legacy::m2()",
            "refuse(stay_not_honoured) h.h:3:1 pin legacy::m2()",
        ],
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
        // WP-193 fix rounds 7 to 9 refused this `inline_mismatch` (the opening was
        // outside `opening_inline`'s whitelist); package K1 refused `crossing` again.
        // From package K3 the fold refuses first, `macro_body` (`kiln/token-uses`):
        // the name is a macro argument or the braces an owned macro's, same pins.
        &["refuse(macro_body) a.cpp:2:1 pin legacy::sub::m()"],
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
        &["refuse(macro_body) a.cpp:2:1 pin legacy::sub::m()"],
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
