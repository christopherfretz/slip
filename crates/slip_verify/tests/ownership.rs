//! Pure cross-observer ownership fold and report tests (`spec/verify.md` §9.6;
//! work package WP-150 stage 3).
//!
//! Covers: T join alone, M join alone, both together, T/M alone (no conflict),
//! `Fixed.name` never joined, M joined on `post` (not `key`), deduplication
//! across many observers with exact least plan position and counts independent
//! of order, truncation to `limit` with exact totals, unkeyable `made` and
//! `fixed` failing closed, `preview_ownership` rejecting non-`ok` / foreign
//! shards, `add_failed_at`, and goldens for the `ownership` JSON + text report
//! section.

mod common;

use common::{Run, d, golden, key, rule};
use slip_model::Status;
use slip_model::json;
use slip_model::keys::KeyKind;
use slip_model::ownership::{FixedAs, FixedEntry, MadeEntry, OwnershipList};
use slip_model::verdict::VerdictKind;
use slip_verify::ownership::{ConflictKind, OwnershipFoldResult, UnkeyableKind, fold_lists};
use slip_verify::run::{RunVerdict, State};

fn main_of(pos: u64) -> Vec<u8> {
    format!("/src/u{pos}.cpp").into_bytes()
}

fn made_list(file: &[u8], entries: Vec<MadeEntry>) -> OwnershipList {
    OwnershipList { file: file.to_vec(), through: Vec::new(), made: entries, fixed: Vec::new() }
}

fn fixed_list(file: &[u8], through: &[u8], entries: Vec<FixedEntry>) -> OwnershipList {
    OwnershipList {
        file: file.to_vec(),
        through: through.to_vec(),
        made: Vec::new(),
        fixed: entries,
    }
}

fn mk_made(k: u8, post: Option<u8>, rule: u64, line: u64) -> MadeEntry {
    MadeEntry { key: key(k), post: post.map(key), rule, line, column: 5 }
}

fn mk_fixed(k: u8, as_: FixedAs, line: u64, name: &str) -> FixedEntry {
    FixedEntry { key: key(k), as_, line, column: 10, name: name.to_owned() }
}

// §9.6: T join alone, M join alone, and one-sided entries (no conflict).
#[test]
fn s9_6_joins_alone_and_one_sided() {
    // T alone (no made): no conflict.
    let f_t = fixed_list(b"/src/dep/d.h", b"", vec![mk_fixed(1, FixedAs::T, 3, "old::hook(int)")]);
    let res = fold_lists(&[(f_t.clone(), 0, 1)], 1, 64, &main_of);
    assert_eq!(res.total_conflicts, 0);
    assert_eq!(res.total_unkeyable, 0);

    // M alone (no made): no conflict (normal case: dependency in target).
    let f_m = fixed_list(b"/src/dep/e.h", b"", vec![mk_fixed(2, FixedAs::M, 4, "fresh::D")]);
    let res = fold_lists(&[(f_m.clone(), 0, 1)], 1, 64, &main_of);
    assert_eq!(res.total_conflicts, 0);
    assert_eq!(res.total_unkeyable, 0);

    // Made alone (no fixed): no conflict.
    let m1 = made_list(b"/src/u1.cpp", vec![mk_made(1, Some(10), 0, 7)]);
    let res = fold_lists(&[(m1.clone(), 1, 1)], 1, 64, &main_of);
    assert_eq!(res.total_conflicts, 0);

    // Split (T join): made.key == fixed_T.key.
    let res = fold_lists(&[(f_t.clone(), 0, 1), (m1.clone(), 1, 1)], 2, 64, &main_of);
    assert_eq!(res.total_conflicts, 1);
    let c = &res.conflicts[0];
    assert_eq!(c.kind, ConflictKind::Split);
    assert_eq!(c.key, key(1));
    assert_eq!(c.name, "old::hook(int)");
    assert_eq!(c.made_file, b"/src/u1.cpp");
    assert_eq!(c.made_line, 7);
    assert_eq!(c.made_rule, 0);
    assert_eq!((c.made_first, c.made_observers), (1, 1));
    assert_eq!(c.made_first_main, b"/src/u1.cpp");
    assert_eq!(c.fixed_file, b"/src/dep/d.h");
    assert_eq!(c.fixed_line, 3);
    assert_eq!((c.fixed_first, c.fixed_observers), (0, 1));
    assert_eq!(c.fixed_first_main, b"/src/u0.cpp");

    // Merge (M join): made.post == Some(fixed_M.key).
    let m2 = made_list(b"/src/u2.cpp", vec![mk_made(20, Some(2), 1, 9)]);
    let res = fold_lists(&[(f_m.clone(), 0, 1), (m2.clone(), 2, 1)], 2, 64, &main_of);
    assert_eq!(res.total_conflicts, 1);
    let c = &res.conflicts[0];
    assert_eq!(c.kind, ConflictKind::Merge);
    assert_eq!(c.key, key(2));
    assert_eq!(c.name, "fresh::D");
    assert_eq!(c.made_rule, 1);
    assert_eq!(c.made_first, 2);
    assert_eq!(c.fixed_first, 0);

    // Both T and M together in one fold.
    let res = fold_lists(&[(f_t, 0, 1), (f_m, 3, 1), (m1, 1, 1), (m2, 2, 1)], 4, 64, &main_of);
    assert_eq!(res.total_conflicts, 2);
    assert_eq!(res.conflicts[0].kind, ConflictKind::Split);
    assert_eq!(res.conflicts[0].key, key(1));
    assert_eq!(res.conflicts[1].kind, ConflictKind::Merge);
    assert_eq!(res.conflicts[1].key, key(2));
}

// §9.6 (WP-146 ruling 2 F1): M joins on `post`, NEVER on `key`, and `Fixed.name`
// is display-only (NEVER joined).
#[test]
fn s9_6_merge_uses_post_and_never_name() {
    // Rename-as-you-move: made has key=key(5) (old::D), post=key(6) (fresh::D2);
    // fixed M has key=key(5) (if M joined on key instead of post this would
    // falsely conflict!).
    let made = made_list(b"/src/u1.cpp", vec![mk_made(5, Some(6), 1, 1)]);
    let fixed = fixed_list(b"/src/dep/e.h", b"", vec![mk_fixed(5, FixedAs::M, 1, "fresh::D")]);
    let res = fold_lists(&[(made, 0, 1), (fixed, 1, 1)], 2, 64, &main_of);
    assert_eq!(res.total_conflicts, 0, "M must join on post, not key");

    // Same display name, different keys: no conflict.
    let made = made_list(b"/src/u1.cpp", vec![mk_made(10, Some(11), 0, 1)]);
    let fixed = fixed_list(b"/src/dep/d.h", b"", vec![mk_fixed(12, FixedAs::T, 1, "old::f")]);
    let res = fold_lists(&[(made, 0, 1), (fixed, 1, 1)], 2, 64, &main_of);
    assert_eq!(res.total_conflicts, 0);
}

// §9.6: the same conflict from many observers is counted once with exact least
// plan position and observer counts, independent of list/observer order.
#[test]
fn s9_6_dedup_and_order_independence() {
    let m_early = made_list(b"/src/a.h", vec![mk_made(7, Some(8), 0, 10)]);
    let m_late = made_list(b"/src/b.h", vec![mk_made(7, Some(8), 0, 20)]);
    let f_early = fixed_list(b"/src/dep/d1.h", b"", vec![mk_fixed(7, FixedAs::T, 3, "old::x")]);
    let f_late = fixed_list(b"/src/dep/d2.h", b"", vec![mk_fixed(7, FixedAs::T, 9, "old::x")]);

    let order_a = vec![
        (m_late.clone(), 5, 3),
        (f_late.clone(), 4, 2),
        (m_early.clone(), 1, 4),
        (f_early.clone(), 0, 5),
    ];
    let order_b = vec![(f_early, 0, 5), (m_early, 1, 4), (f_late, 4, 2), (m_late, 5, 3)];
    let ra = fold_lists(&order_a, 14, 64, &main_of);
    let rb = fold_lists(&order_b, 14, 64, &main_of);
    assert_eq!(ra, rb, "fold output must not depend on input/arrival order");
    assert_eq!(ra.total_conflicts, 1);
    let c = &ra.conflicts[0];
    assert_eq!(c.made_first, 1);
    assert_eq!(c.made_first_main, b"/src/u1.cpp");
    assert_eq!(c.made_file, b"/src/a.h");
    assert_eq!(c.made_observers, 7);
    assert_eq!(c.fixed_first, 0);
    assert_eq!(c.fixed_first_main, b"/src/u0.cpp");
    assert_eq!(c.fixed_file, b"/src/dep/d1.h");
    assert_eq!(c.fixed_observers, 7);
}

// §9.6 (WP-150 item 9): unkeyable made (`post: None`) and unkeyable fixed
// (`FixedAs::Unkeyable`) are reported, deduplicated, and forbid `verified`.
#[test]
fn s9_6_unkeyable_entries_and_truncation() {
    let m = made_list(
        b"/src/deep_own.h",
        vec![mk_made(1, None, 0, 5), mk_made(2, None, 0, 6), mk_made(3, Some(4), 0, 7)],
    );
    let f = fixed_list(
        b"/src/dep/deep_dep.h",
        b"",
        vec![
            mk_fixed(1, FixedAs::T, 2, "old::deep::X"),
            mk_fixed(9, FixedAs::Unkeyable, 8, "fresh::deep::Y"),
        ],
    );
    // Limit = 1: total_unkeyable = 3 (two made + one fixed), listed = 1.
    // Also key(1) STILL joins on T even though its post is None!
    let res = fold_lists(&[(m, 2, 1), (f, 0, 2)], 3, 1, &main_of);
    assert_eq!(res.total_conflicts, 1, "made with post=None still participates in T join");
    assert_eq!(res.conflicts[0].kind, ConflictKind::Split);
    assert_eq!(res.conflicts[0].key, key(1));
    assert_eq!(res.total_unkeyable, 3);
    assert_eq!(res.unkeyable.len(), 1);
    assert_eq!(res.unkeyable[0].kind, UnkeyableKind::Made);
    assert_eq!(res.unkeyable[0].key, key(1));
    assert_eq!(res.issue_count(), 4);
}

// §9.6: `Report::preview_ownership` ignores non-ok / foreign shards, returns
// `Some(false)` for `Unverifiable`, and `Some(true)` for `Verified`/`Mismatch`.
// `Report::add_failed_at` records `Failed` without folding any sections.
#[test]
fn s9_6_preview_ownership_and_add_failed_at() {
    let run = Run::new(vec![rule(KeyKind::Namespace, "old", "fresh")], None);
    let report = run.report();

    // Valid Verified and Mismatch -> Some(true).
    let verified = run.verified(0xa0);
    assert_eq!(
        report.preview_ownership(&verified.observer, Some(&verified), common::MAP_OK),
        Some(true)
    );
    let mismatch = run.mismatch(0xa1);
    assert_eq!(
        report.preview_ownership(&mismatch.observer, Some(&mismatch), common::MAP_OK),
        Some(true)
    );

    // Valid Unverifiable -> Some(false) (check blobs, do not fold).
    let unv = run.unverifiable(0xa2, "guard G2");
    assert_eq!(report.preview_ownership(&unv.observer, Some(&unv), common::MAP_OK), Some(false));

    // Not `ok` (Diagnosed / Rejected / Failed) -> None.
    for status in [Status::Diagnosed, Status::Rejected, Status::Failed] {
        let shard = run.unparsed(0xa3, status, "err");
        assert_eq!(report.preview_ownership(&shard.observer, Some(&shard), common::MAP_OK), None);
    }

    // Foreign shard (wrong round / wrong observer / bad map) -> None.
    let mut foreign = run.verified(0xa4);
    foreign.round += 1;
    assert_eq!(report.preview_ownership(&foreign.observer, Some(&foreign), common::MAP_OK), None);
    assert_eq!(report.preview_ownership(&d(0xa5), Some(&verified), common::MAP_OK), None);
    assert_eq!(
        report.preview_ownership(
            &verified.observer,
            Some(&verified),
            Some(common::map_of(Status::Failed))
        ),
        None
    );

    // `add_failed_at` marks observer Failed and forbids Verified.
    let mut failed_report = run.report();
    failed_report.add_failed_at(
        0,
        &d(0xa0),
        b"/m/a0.cc",
        "ownership list 1111 is missing".to_owned(),
    );
    assert_eq!(
        failed_report.states()[State::ALL.iter().position(|&s| s == State::Failed).unwrap()],
        1
    );
    assert_eq!(failed_report.verdict(), RunVerdict::Incomplete);
    assert!(
        failed_report.error_lines().contains("ownership list 1111 is missing"),
        "{}",
        failed_report.error_lines()
    );
}

// §9.6: Golden for `slip.verify.v1` JSON + text report with `ownership` section
// (split, merge with `through`, unkeyable made, unkeyable fixed), and verifying
// that individual observer states stay `verified` while the run verdict is
// `not_verified`.
#[test]
fn s9_6_ownership_report_golden() {
    let run = Run::new(vec![rule(KeyKind::Namespace, "old", "fresh")], None);
    let mut r = run.report();
    let v = run.verdict(VerdictKind::Verified);
    let s0 = run.ok(0xa0, v.clone(), &[], &[]);
    let s1 = run.ok(0xa1, v, &[], &[]);
    r.add_at(0, &s0.observer, b"/src/u0.cpp", Some(&s0), common::MAP_OK);
    r.add_at(1, &s1.observer, b"/src/u1.cpp", Some(&s1), common::MAP_OK);

    // Construct fold result with:
    // 1. Split conflict on key(1): old::hook(int)
    // 2. Merge conflict on key(2) with `through`: fresh::g(int)
    // 3. Unkeyable made on key(3)
    // 4. Unkeyable fixed on key(4)
    let lists = vec![
        (
            fixed_list(
                b"/src/dep/d.h",
                b"",
                vec![
                    mk_fixed(1, FixedAs::T, 3, "old::hook(int)"),
                    mk_fixed(4, FixedAs::Unkeyable, 12, "fresh::deep::Z"),
                ],
            ),
            0,
            1,
        ),
        (
            fixed_list(
                b"/src/own/own.h",
                b"/src/dep/ro_inc.h",
                vec![mk_fixed(2, FixedAs::M, 1, "fresh::g(int)")],
            ),
            0,
            1,
        ),
        (
            made_list(
                b"/src/u1.cpp",
                vec![
                    mk_made(1, Some(10), 0, 5),
                    mk_made(3, None, 0, 8),
                    mk_made(20, Some(2), 0, 14),
                ],
            ),
            1,
            1,
        ),
    ];
    let fold: OwnershipFoldResult = fold_lists(&lists, 2, 64, &main_of);
    r.set_ownership(fold);

    // Observers stay `verified`; run verdict is `not_verified`.
    assert_eq!(r.states()[0], 2, "both observers remain verified");
    assert_eq!(r.verdict(), RunVerdict::NotVerified);
    assert_eq!(r.error_lines(), "", "no observer failed or mismatched");

    golden("ownership", "report.json", &json::write_pretty(&r.to_json()).unwrap());
    let text = format!("{}{}\n", r.to_text(), r.verdict_line());
    golden("ownership", "report.txt", &text);

    // Also verify unkeyable alone (0 conflicts, 1 unkeyable) forbids verified.
    let mut r_unk = run.report();
    r_unk.add_at(0, &s0.observer, b"/src/u0.cpp", Some(&s0), common::MAP_OK);
    let unk_only = fold_lists(
        &[(made_list(b"/src/deep.cpp", vec![mk_made(9, None, 0, 1)]), 0, 1)],
        1,
        64,
        &main_of,
    );
    assert_eq!(unk_only.total_conflicts, 0);
    assert_eq!(unk_only.total_unkeyable, 1);
    r_unk.set_ownership(unk_only);
    assert_eq!(r_unk.verdict(), RunVerdict::NotVerified);

    // And zero conflicts + zero unkeyable keeps Verified.
    let mut r_ok = run.report();
    r_ok.add_at(0, &s0.observer, b"/src/u0.cpp", Some(&s0), common::MAP_OK);
    r_ok.set_ownership(OwnershipFoldResult {
        folded_observers: 1,
        ..OwnershipFoldResult::default()
    });
    assert_eq!(r_ok.verdict(), RunVerdict::Verified);
}

// §9.6: `set_ownership` panics in a run without rules.
#[test]
#[should_panic(expected = "Report::set_ownership in a run without rules")]
fn s9_6_set_ownership_without_rules_panics() {
    let run = Run::new(vec![], None);
    let mut r = run.report();
    r.set_ownership(OwnershipFoldResult::default());
}

// §9.6: `set_ownership_counters` panics in a run without rules.
#[test]
#[should_panic(expected = "Report::set_ownership_counters in a run without rules")]
fn s9_6_set_ownership_counters_without_rules_panics() {
    let run = Run::new(vec![], None);
    let mut r = run.report();
    r.set_ownership_counters([("verify.ownership.peak.part_bytes", 1)]);
}

// §9.6: `set_ownership_counters` emits `ownership.counters` in JSON without
// affecting the verdict, and omits `counters` when empty.
#[test]
fn s9_6_ownership_counters_in_json() {
    let run = Run::new(vec![rule(KeyKind::Namespace, "old", "fresh")], None);
    let mut r = run.report();
    let s0 = run.ok(0xa0, run.verdict(VerdictKind::Verified), &[], &[]);
    r.add_at(0, &s0.observer, b"/src/u0.cpp", Some(&s0), common::MAP_OK);
    r.set_ownership(OwnershipFoldResult { folded_observers: 1, ..OwnershipFoldResult::default() });
    assert!(r.to_json().get("ownership").and_then(|o| o.get("counters")).is_none());

    r.set_ownership_counters([
        ("verify.ownership.peak.meta_bytes", 128),
        ("verify.ownership.peak.part_bytes", 512),
    ]);
    assert_eq!(r.ownership_counters().get("verify.ownership.peak.meta_bytes"), Some(&128));
    assert_eq!(r.ownership_counters().get("verify.ownership.peak.part_bytes"), Some(&512));
    assert_eq!(r.verdict(), RunVerdict::Verified);
    let j = r.to_json();
    let c = j.get("ownership").and_then(|o| o.get("counters")).expect("ownership.counters");
    assert_eq!(c.get("verify.ownership.peak.meta_bytes").and_then(json::Value::as_u64), Some(128));
    assert_eq!(c.get("verify.ownership.peak.part_bytes").and_then(json::Value::as_u64), Some(512));
    assert!(c.get("verify.ownership.cmdline_skipped_groups").is_none());
}

// WP-180 limit (iii) option (c): section 47 (`cmdline_skipped`) folds
// deterministically across observers regardless of arrival order, exposes
// `verify.ownership.cmdline_skipped_groups` and per-site notes in JSON and
// text, and NEVER refuses the run.
#[allow(clippy::too_many_lines, reason = "tests forward/reverse fold, JSON, text, and counters")]
#[test]
fn wp180_limit_iii_cmdline_skipped_folds_deterministically_without_refusal() {
    use slip_model::ownership::CmdlineSkipped;
    use slip_verify::run::CMDLINE_SKIPPED_COUNTER;

    let run = Run::new(vec![rule(KeyKind::Namespace, "old", "fresh")], None);
    let mut s0 = run.ok(0xb0, run.verdict(VerdictKind::Verified), &[], &[]);
    s0.cmdline_skipped = Some(vec![
        CmdlineSkipped {
            file: b"/src/dep/dep.h".to_vec(),
            line: 1,
            column: 1,
            count: 2,
            macros: vec!["DEP_A".to_owned()],
        },
        CmdlineSkipped {
            file: b"/src/dep/other.h".to_vec(),
            line: 5,
            column: 1,
            count: 1,
            macros: vec!["DEP_Z".to_owned()],
        },
    ]);
    let mut s1 = run.ok(0xb1, run.verdict(VerdictKind::Verified), &[], &[]);
    s1.cmdline_skipped = Some(vec![CmdlineSkipped {
        file: b"/src/dep/dep.h".to_vec(),
        line: 1,
        column: 1,
        count: 1,
        macros: vec!["DEP_B".to_owned()],
    }]);
    let s2 = run.ok(0xb2, run.verdict(VerdictKind::Verified), &[], &[]);

    let build = |reverse: bool| {
        let mut r = run.report();
        if reverse {
            r.add_at(2, &s2.observer, b"/src/u2.cpp", Some(&s2), common::MAP_OK);
            r.add_at(1, &s1.observer, b"/src/u1.cpp", Some(&s1), common::MAP_OK);
            r.add_at(0, &s0.observer, b"/src/u0.cpp", Some(&s0), common::MAP_OK);
            r.set_ownership_counters([("verify.ownership.peak.meta_bytes", 64)]);
        } else {
            r.set_ownership_counters([("verify.ownership.peak.meta_bytes", 64)]);
            r.add_at(0, &s0.observer, b"/src/u0.cpp", Some(&s0), common::MAP_OK);
            r.add_at(1, &s1.observer, b"/src/u1.cpp", Some(&s1), common::MAP_OK);
            r.add_at(2, &s2.observer, b"/src/u2.cpp", Some(&s2), common::MAP_OK);
        }
        r.set_ownership(OwnershipFoldResult {
            folded_observers: 3,
            ..OwnershipFoldResult::default()
        });
        r
    };

    let fwd = build(false);
    let rev = build(true);
    assert_eq!(fwd.verdict(), RunVerdict::Verified);
    assert_eq!(rev.verdict(), RunVerdict::Verified);
    assert_eq!(fwd.cmdline_skipped_groups(), 4);
    assert_eq!(rev.cmdline_skipped_groups(), 4);
    assert_eq!(fwd.cmdline_skipped(), rev.cmdline_skipped());
    assert_eq!(fwd.to_text(), rev.to_text());
    assert_eq!(fwd.to_json(), rev.to_json());

    let sites = fwd.cmdline_skipped();
    assert_eq!(sites.len(), 2);
    assert_eq!(sites[0].file, b"/src/dep/dep.h");
    assert_eq!((sites[0].line, sites[0].column), (1, 1));
    assert_eq!(sites[0].macros, vec!["DEP_A", "DEP_B"]);
    assert_eq!((sites[0].groups, sites[0].observers), (3, 2));
    assert_eq!(
        (sites[0].first_position, sites[0].first.as_slice()),
        (0, b"/src/u0.cpp".as_slice())
    );
    assert_eq!(sites[1].file, b"/src/dep/other.h");
    assert_eq!(sites[1].macros, vec!["DEP_Z"]);
    assert_eq!((sites[1].groups, sites[1].observers), (1, 1));

    assert_eq!(fwd.ownership_counters().get(CMDLINE_SKIPPED_COUNTER), Some(&4));
    assert_eq!(fwd.ownership_counters().get("verify.ownership.peak.meta_bytes"), Some(&64));

    let j = fwd.to_json();
    let cs = j
        .get("agreement")
        .and_then(|a| a.get("cmdline_skipped"))
        .expect("agreement.cmdline_skipped");
    assert_eq!(cs.get("groups").and_then(json::Value::as_u64), Some(4));
    assert_eq!(cs.get("sites").and_then(json::Value::as_u64), Some(2));
    assert_eq!(
        fwd.cmdline_skipped_by_macro(),
        vec![("DEP_A".to_owned(), 2), ("DEP_B".to_owned(), 1), ("DEP_Z".to_owned(), 1)]
    );
    let by_macro = cs.get("by_macro").and_then(json::Value::as_array).expect("by_macro");
    assert_eq!(by_macro.len(), 3);
    assert_eq!(
        (
            by_macro[0].get("macro").and_then(json::Value::as_str),
            by_macro[0].get("groups").and_then(json::Value::as_u64),
        ),
        (Some("DEP_A"), Some(2))
    );
    assert_eq!(
        (
            by_macro[1].get("macro").and_then(json::Value::as_str),
            by_macro[1].get("groups").and_then(json::Value::as_u64),
        ),
        (Some("DEP_B"), Some(1))
    );
    assert_eq!(
        (
            by_macro[2].get("macro").and_then(json::Value::as_str),
            by_macro[2].get("groups").and_then(json::Value::as_u64),
        ),
        (Some("DEP_Z"), Some(1))
    );
    let listed = cs.get("listed").and_then(json::Value::as_array).expect("listed");
    assert_eq!(listed.len(), 2);
    assert_eq!(
        j.get("ownership")
            .and_then(|o| o.get("counters"))
            .and_then(|c| c.get(CMDLINE_SKIPPED_COUNTER))
            .and_then(json::Value::as_u64),
        Some(4)
    );

    let txt = fwd.to_text();
    assert!(
        txt.contains(
            "note: verify.ownership.cmdline_skipped_groups 4 across 2 site(s) (command-line macro \
             skipped read-only conditional group; indeterminate where it holds an inclusion, \
             limit (iii))\n"
        ),
        "{txt}"
    );
    assert!(txt.contains("note: cmdline skipped by macro: DEP_A=2, DEP_B=1, DEP_Z=1\n"), "{txt}");
    assert!(
        txt.contains(
            "note: cmdline skipped group at /src/dep/dep.h:1:1 (DEP_A, DEP_B) in 2 observer(s) \
             (first /src/u0.cpp)\n"
        ),
        "{txt}"
    );
    assert!(
        txt.contains(
            "note: cmdline skipped group at /src/dep/other.h:5:1 (DEP_Z) in 1 observer(s) \
             (first /src/u0.cpp)\n"
        ),
        "{txt}"
    );
}

// WP-180 limit (iii): section 47 in a run without rules is refused as not this
// run's shard (`State::Failed`), and absence produces no JSON/text/counter.
#[test]
fn wp180_limit_iii_cmdline_skipped_refused_without_rules_and_absent_when_empty() {
    use slip_model::ownership::CmdlineSkipped;
    use slip_verify::run::State;

    let run_no_rules = Run::new(vec![], None);
    let mut s = run_no_rules.ok(0xc0, run_no_rules.verdict(VerdictKind::Verified), &[], &[]);
    s.cmdline_skipped = Some(vec![CmdlineSkipped {
        file: b"/src/dep/dep.h".to_vec(),
        line: 1,
        column: 1,
        count: 1,
        macros: vec!["DEP_NO_Y".to_owned()],
    }]);
    let mut r = run_no_rules.report();
    r.add_at(0, &s.observer, b"/src/u0.cpp", Some(&s), common::MAP_OK);
    let failed = State::ALL.iter().position(|&st| st == State::Failed).unwrap();
    assert_eq!(r.states()[failed], 1);
    assert!(r.error_lines().contains("cmdline_skipped"), "{}", r.error_lines());

    // Absence under rules: no counter, no JSON field, no note line.
    let run = Run::new(vec![rule(KeyKind::Namespace, "old", "fresh")], None);
    let s_clean = run.ok(0xc1, run.verdict(VerdictKind::Verified), &[], &[]);
    let mut r2 = run.report();
    r2.add_at(0, &s_clean.observer, b"/src/u0.cpp", Some(&s_clean), common::MAP_OK);
    r2.set_ownership(OwnershipFoldResult { folded_observers: 1, ..OwnershipFoldResult::default() });
    assert_eq!(r2.verdict(), RunVerdict::Verified);
    assert_eq!(r2.cmdline_skipped_groups(), 0);
    assert!(r2.cmdline_skipped().is_empty());
    assert!(r2.to_json().get("agreement").and_then(|a| a.get("cmdline_skipped")).is_none());
    assert!(!r2.to_text().contains("cmdline"));
}

// WP-180 limit (iii) follow-up (SF-F2): text caps per-site lines at TEXT_MAX
// (100) with `... more (see the report)`, while JSON writes EVERY site so the
// text line never promises more than the JSON holds.
#[test]
fn wp180_limit_iii_cmdline_skipped_truncates_at_100() {
    use slip_model::ownership::CmdlineSkipped;

    let run = Run::new(vec![rule(KeyKind::Namespace, "old", "fresh")], None);
    let mut s = run.ok(0xc2, run.verdict(VerdictKind::Verified), &[], &[]);
    s.cmdline_skipped = Some(
        (1..=105)
            .map(|line| CmdlineSkipped {
                file: b"/src/dep/dep.h".to_vec(),
                line,
                column: 1,
                count: 1,
                macros: vec!["M".to_owned()],
            })
            .collect(),
    );
    let mut r = run.report();
    r.add_at(0, &s.observer, b"/src/u0.cpp", Some(&s), common::MAP_OK);
    assert_eq!(r.verdict(), RunVerdict::Verified);
    assert_eq!(r.cmdline_skipped_groups(), 105);
    let txt = r.to_text();
    assert_eq!(
        txt.lines().filter(|l| l.starts_with("note: cmdline skipped group at ")).count(),
        100,
        "{txt}"
    );
    assert!(txt.contains("note: cmdline skipped group: 5 more (see the report)\n"), "{txt}");
    let cs = r.to_json().get("agreement").and_then(|a| a.get("cmdline_skipped")).unwrap().clone();
    assert_eq!(cs.get("groups").and_then(json::Value::as_u64), Some(105));
    assert_eq!(cs.get("sites").and_then(json::Value::as_u64), Some(105));
    assert_eq!(cs.get("listed").and_then(json::Value::as_array).unwrap().len(), 105);
}

// WP-180 limit (iii) follow-up (SF-F4, kills F-M6): two groups at one site in
// one shard must fold to `groups == 2`, `sites == 1`, `listed[0].groups == 2`,
// `listed[0].observers == 1`.
#[test]
fn wp180_limit_iii_fu_two_groups_one_site_one_shard_fm6() {
    use slip_model::ownership::CmdlineSkipped;

    let run = Run::new(vec![rule(KeyKind::Namespace, "old", "fresh")], None);
    let mut s = run.ok(0xc3, run.verdict(VerdictKind::Verified), &[], &[]);
    s.cmdline_skipped = Some(vec![CmdlineSkipped {
        file: b"/src/dep/twice.h".to_vec(),
        line: 1,
        column: 1,
        count: 2,
        macros: vec!["DEP_NO_Y".to_owned()],
    }]);
    let mut r = run.report();
    r.add_at(0, &s.observer, b"/src/u0.cpp", Some(&s), common::MAP_OK);
    assert_eq!(r.verdict(), RunVerdict::Verified);
    assert_eq!(r.cmdline_skipped_groups(), 2);
    let cs = r.to_json().get("agreement").and_then(|a| a.get("cmdline_skipped")).unwrap().clone();
    assert_eq!(cs.get("groups").and_then(json::Value::as_u64), Some(2));
    assert_eq!(cs.get("sites").and_then(json::Value::as_u64), Some(1));
    let listed = cs.get("listed").and_then(json::Value::as_array).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].get("groups").and_then(json::Value::as_u64), Some(2));
    assert_eq!(listed[0].get("observers").and_then(json::Value::as_u64), Some(1));
}

// WP-180 limit (iii) Fix Round 1 (N-g1): top-20 root-macro breakdown in both
// JSON (`agreement.cmdline_skipped.by_macro`) and text (`note: cmdline skipped
// by macro (top 20 of N): ...`), sorted descending by group count with
// deterministic ascending macro-name tie-break across the top-20 cutoff and
// independent of observer arrival order.
#[allow(
    clippy::too_many_lines,
    reason = "tests >20 macros, tie-breaking, order independence, JSON and text"
)]
#[test]
fn wp180_limit_iii_fr1_by_macro_top20_tiebreak_n_g1() {
    use slip_model::ownership::CmdlineSkipped;

    let run = Run::new(vec![rule(KeyKind::Namespace, "old", "fresh")], None);
    // 25 distinct root macros:
    // - `_GNU_SOURCE`: 15_092 (split across two observers: 10_000 + 5_092)
    // - `HI_01`..`HI_15`: 15 macros with counts 201..=215
    // - 6 macros tied at count 50 spanning ranks 17..=22 (`TIE_F`, `TIE_B`,
    //   `TIE_E`, `TIE_A`, `TIE_D`, `TIE_C`) -> `TIE_A`, `TIE_B`, `TIE_C`,
    //   `TIE_D` make top 20 (ranks 17..=20); `TIE_E` and `TIE_F` are dropped!
    // - 3 low-count macros (`LOW_1`, `LOW_2`, `LOW_3`) with counts 1..=3.
    let mut e0 = vec![CmdlineSkipped {
        file: b"/src/dep/gnu.h".to_vec(),
        line: 1,
        column: 1,
        count: 10_000,
        macros: vec!["_GNU_SOURCE".to_owned()],
    }];
    for i in 1..=15u64 {
        e0.push(CmdlineSkipped {
            file: b"/src/dep/hi.h".to_vec(),
            line: i,
            column: 1,
            count: 200 + i,
            macros: vec![format!("HI_{i:02}")],
        });
    }
    let ties = ["TIE_F", "TIE_B", "TIE_E", "TIE_A", "TIE_D", "TIE_C"];
    for (idx, name) in ties.iter().enumerate() {
        e0.push(CmdlineSkipped {
            file: b"/src/dep/tie.h".to_vec(),
            line: idx as u64 + 1,
            column: 1,
            count: 50,
            macros: vec![(*name).to_owned()],
        });
    }
    e0.sort_by(|a, b| (&a.file, a.line, a.column).cmp(&(&b.file, b.line, b.column)));

    let mut e1 = vec![
        CmdlineSkipped {
            file: b"/src/dep/gnu.h".to_vec(),
            line: 1,
            column: 1,
            count: 5_092,
            macros: vec!["_GNU_SOURCE".to_owned()],
        },
        // Multi-macro entry: count=3 attributes 3 to both `LOW_2` and `LOW_3`.
        CmdlineSkipped {
            file: b"/src/dep/low.h".to_vec(),
            line: 1,
            column: 1,
            count: 3,
            macros: vec!["LOW_2".to_owned(), "LOW_3".to_owned()],
        },
        CmdlineSkipped {
            file: b"/src/dep/low.h".to_vec(),
            line: 2,
            column: 1,
            count: 1,
            macros: vec!["LOW_1".to_owned()],
        },
    ];
    e1.sort_by(|a, b| (&a.file, a.line, a.column).cmp(&(&b.file, b.line, b.column)));

    let mut s0 = run.ok(0xd0, run.verdict(VerdictKind::Verified), &[], &[]);
    s0.cmdline_skipped = Some(e0);
    let mut s1 = run.ok(0xd1, run.verdict(VerdictKind::Verified), &[], &[]);
    s1.cmdline_skipped = Some(e1);

    let build = |rev: bool| {
        let mut r = run.report();
        if rev {
            r.add_at(1, &s1.observer, b"/src/u1.cpp", Some(&s1), common::MAP_OK);
            r.add_at(0, &s0.observer, b"/src/u0.cpp", Some(&s0), common::MAP_OK);
        } else {
            r.add_at(0, &s0.observer, b"/src/u0.cpp", Some(&s0), common::MAP_OK);
            r.add_at(1, &s1.observer, b"/src/u1.cpp", Some(&s1), common::MAP_OK);
        }
        r
    };
    let fwd = build(false);
    let rev = build(true);
    assert_eq!(fwd.to_json(), rev.to_json());
    assert_eq!(fwd.to_text(), rev.to_text());

    let mut expected: Vec<(String, u64)> = vec![("_GNU_SOURCE".to_owned(), 15_092)];
    for i in (1..=15u64).rev() {
        expected.push((format!("HI_{i:02}"), 200 + i));
    }
    expected.extend([
        ("TIE_A".to_owned(), 50),
        ("TIE_B".to_owned(), 50),
        ("TIE_C".to_owned(), 50),
        ("TIE_D".to_owned(), 50),
    ]);
    assert_eq!(expected.len(), 20);
    assert_eq!(fwd.cmdline_skipped_by_macro(), expected);

    let j = fwd.to_json();
    let cs = j.get("agreement").and_then(|a| a.get("cmdline_skipped")).unwrap();
    let by_macro = cs.get("by_macro").and_then(json::Value::as_array).expect("by_macro");
    assert_eq!(by_macro.len(), 20);
    let json_pairs: Vec<(String, u64)> = by_macro
        .iter()
        .map(|v| {
            (
                v.get("macro").and_then(json::Value::as_str).unwrap().to_owned(),
                v.get("groups").and_then(json::Value::as_u64).unwrap(),
            )
        })
        .collect();
    assert_eq!(json_pairs, expected);

    let txt = fwd.to_text();
    let want_parts: Vec<String> = expected.iter().map(|(m, c)| format!("{m}={c}")).collect();
    let want_line =
        format!("note: cmdline skipped by macro (top 20 of 25): {}\n", want_parts.join(", "));
    assert!(txt.contains(&want_line), "missing top-20 line:\nwant: {want_line}\ngot:\n{txt}");
    assert!(!txt.contains("TIE_E=50"), "TIE_E must be truncated out of top 20: {txt}");
    assert!(!txt.contains("TIE_F=50"), "TIE_F must be truncated out of top 20: {txt}");
}

// Re-check h, N-h1 (design 180r §4, U5): the per-macro breakdown credits each
// macro of a site's union with the site's whole count. h14 (`dep/x.h:1`
// counted twice in one translation unit, once under `A` and once under `B`,
// `rules::wp180_limit_iii_named_bounds_line_counter_balanced_shift`) is one
// section 47 entry `count 2, [A, B]`, so `A` and `B` are each credited 2 and
// the per-macro figures sum to 4, more than the total of 2.
#[test]
fn wp180_by_macro_credits_site_union() {
    use slip_model::ownership::CmdlineSkipped;

    let run = Run::new(vec![rule(KeyKind::Namespace, "old", "fresh")], None);
    let mut s = run.ok(0xd4, run.verdict(VerdictKind::Verified), &[], &[]);
    s.cmdline_skipped = Some(vec![CmdlineSkipped {
        file: b"/src/dep/x.h".to_vec(),
        line: 1,
        column: 1,
        count: 2,
        macros: vec!["A".to_owned(), "B".to_owned()],
    }]);
    let mut r = run.report();
    r.add_at(0, &s.observer, b"/src/u0.cpp", Some(&s), common::MAP_OK);
    assert_eq!(r.verdict(), RunVerdict::Verified);
    assert_eq!(r.cmdline_skipped_groups(), 2);
    let by = r.cmdline_skipped_by_macro();
    assert_eq!(by, vec![("A".to_owned(), 2), ("B".to_owned(), 2)]);
    assert!(by.iter().map(|(_, n)| n).sum::<u64>() > r.cmdline_skipped_groups());
    assert!(r.to_text().contains("note: cmdline skipped by macro: A=2, B=2\n"), "{}", r.to_text());
}
