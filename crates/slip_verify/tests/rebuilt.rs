//! WP-118 R7.3 and R1.3 (`spec/verify.md` §9.1, §9.4): the fold of
//! section 33 (`rebuilt_use`) over shards written by hand: `relied` (an
//! entry only an `unverifiable` observer relied on is not unused), unused
//! entries, `declares` with each count the greatest over observers, hints
//! printed only for `mismatch` or stale observers, the caps, and an index
//! out of range making the run `incomplete`.

mod common;

use common::{Run, d, rule, used};
use slip_model::Shard;
use slip_model::agreement::{Declares, RebuiltUse};
use slip_model::json;
use slip_model::keys::KeyKind;
use slip_model::transform::Ownership;
use slip_model::verdict::VerdictKind;
use slip_verify::run::{Report, RunVerdict, State};

/// One rule, the run's files `/s` owned and `/b/a` and `/b/c` rebuilt.
fn run() -> Run {
    let mut run = Run::new(vec![rule(KeyKind::Namespace, "n", "m")], None);
    let files = Ownership {
        owned: vec![b"/s".to_vec()],
        readonly: vec![],
        rebuilt: vec![b"/b/a".to_vec(), b"/b/c".to_vec()],
    };
    run.declared = run.declared.clone().with_files(Some(files));
    run
}

fn with(mut s: Shard, section: RebuiltUse) -> Shard {
    s.rebuilt_use = Some(section);
    s.validate().expect("a valid shard");
    s
}

fn relied(r: &[u64]) -> RebuiltUse {
    RebuiltUse { relied: r.to_vec(), ..RebuiltUse::default() }
}

fn row(file: &str, rule: u64, mapped: u64, left: u64, left_kept: u64) -> Declares {
    Declares { file: file.as_bytes().to_vec(), rule, mapped, left, left_kept }
}

fn hints(files: &[String]) -> RebuiltUse {
    RebuiltUse {
        hints: files.iter().map(|f| f.as_bytes().to_vec()).collect(),
        ..RebuiltUse::default()
    }
}

/// `add_at` at the next position with main file `/m/<obs>.cc` and the
/// build directory `/b`.
fn add(r: &mut Report, position: u64, s: &Shard) {
    let main = format!("/m/{:02x}.cc", s.observer.0[0]);
    r.add_at(position, &s.observer, main.as_bytes(), Some(s), common::MAP_OK);
    r.directory_at(position, b"/b");
}

fn lines(r: &Report, prefix: &str) -> Vec<String> {
    r.to_text().lines().filter(|l| l.starts_with(prefix)).map(str::to_owned).collect()
}

fn json(r: &Report) -> String {
    json::write_compact(&r.to_json()).unwrap()
}

#[test]
fn relied_over_every_ok_shard_whatever_its_verdict() {
    let run = run();
    let mut r = run.report();
    add(&mut r, 0, &with(run.verified(0xa0), relied(&[0])));
    add(&mut r, 1, &with(run.unverifiable(0xa1, "post-image: x"), relied(&[1])));
    assert_eq!(
        lines(&r, "rebuilt /b/"),
        ["rebuilt /b/a relied on by 1 observer(s)", "rebuilt /b/c relied on by 1 observer(s)"]
    );
    assert!(lines(&r, "unused rebuilt").is_empty());
    assert!(
        json(&r).contains(
            r#""rebuilt":{"entries":[{"path":"/b/a","observers":1},{"path":"/b/c","observers":1}]"#
        ),
        "{}",
        json(&r)
    );

    let mut r = run.report();
    add(&mut r, 0, &with(run.verified(0xa0), relied(&[0])));
    add(&mut r, 1, &run.verified(0xa1));
    assert_eq!(lines(&r, "unused rebuilt"), ["unused rebuilt /b/c"]);
    // An unused entry changes no verdict.
    assert_eq!(r.verdict(), RunVerdict::Verified);
}

#[test]
fn declares_counts_are_the_greatest_over_observers() {
    let run = run();
    let mut r = run.report();
    let a = RebuiltUse {
        declares: vec![row("/b/a/x.h", 0, 1, 2, 0), row("/b/a/y.h", 0, 4, 0, 1)],
        ..RebuiltUse::default()
    };
    let b = RebuiltUse { declares: vec![row("/b/a/x.h", 0, 3, 1, 5)], ..RebuiltUse::default() };
    add(&mut r, 0, &with(run.verified(0xa0), a));
    add(&mut r, 1, &with(run.mismatch(0xa1), b));
    let j = json(&r);
    assert!(
        j.contains(
            r#""declares":[{"file":"/b/a/x.h","rule":0,"observers":2,"mapped":3,"left":2,"left_kept":5},{"file":"/b/a/y.h","rule":0,"observers":1,"mapped":4,"left":0,"left_kept":1}]"#
        ),
        "{j}"
    );
    // Only rows with `left > 0` have a line; `entit(y|ies)` by the count.
    assert_eq!(
        lines(&r, "rebuilt file"),
        [
            "rebuilt file /b/a/x.h still declares 2 entities under the name rule 0 says was left (not regenerated)"
        ]
    );
    let mut r = run.report();
    let one = RebuiltUse { declares: vec![row("/b/a/x.h", 0, 0, 1, 0)], ..RebuiltUse::default() };
    add(&mut r, 0, &with(run.verified(0xa0), one));
    assert_eq!(
        lines(&r, "rebuilt file"),
        [
            "rebuilt file /b/a/x.h still declares 1 entity under the name rule 0 says was left (not regenerated)"
        ]
    );
}

#[test]
fn hints_printed_for_mismatch_or_stale_observers_only() {
    let run = run();
    let hint = || hints(&["/b/u.cpp".to_owned()]);
    // Verified: the cut cost nothing; the JSON has the hint.
    let mut r = run.report();
    add(&mut r, 0, &with(run.verified(0xa0), hint()));
    assert!(lines(&r, "hint:").is_empty());
    assert!(
        json(&r).contains(
            r#""hints":[{"file":"/b/u.cpp","directory":"/b","observers":1,"first":"/m/a0.cc"}]"#
        ),
        "{}",
        json(&r)
    );
    // Mismatch.
    let mut r = run.report();
    add(&mut r, 0, &with(run.verified(0xa0), hint()));
    add(&mut r, 1, &with(run.mismatch(0xa1), hint()));
    assert_eq!(
        lines(&r, "hint:"),
        [
            "hint: /b/u.cpp is read-only, is under the build directory /b, and makes code of the run read-only in 1 observer(s) (first /m/a1.cc); if the build writes it again from source, pass --rebuilt /b/u.cpp (only if no binary outside this run was compiled against it)"
        ]
    );
    // Stale for a rule.
    let mut r = run.report();
    let v = run.verdict(VerdictKind::Verified);
    add(&mut r, 0, &with(run.ok(0xa0, v, &[], &[used(0, 0, 1)]), hint()));
    assert_eq!(count(&r, State::Verified), 1);
    assert_eq!(lines(&r, "hint:").len(), 1);
    // Unverifiable (WP-118 review S5): the cut did not make the verdict,
    // so no line; the JSON still has the hint.
    let mut r = run.report();
    add(&mut r, 0, &with(run.unverifiable(0xa1, "post-image: x"), hint()));
    assert_eq!(count(&r, State::Unverifiable), 1);
    assert!(lines(&r, "hint:").is_empty(), "{:?}", lines(&r, "hint:"));
    assert!(json(&r).contains(r#""hints":[{"file":"/b/u.cpp""#), "{}", json(&r));
}

fn count(r: &Report, st: State) -> u64 {
    r.states()[State::ALL.iter().position(|&x| x == st).unwrap()]
}

#[test]
fn the_caps() {
    let mut run = run();
    run.plan_observers = 20;
    let mut r = run.report();
    // 101 rows with `left > 0`, over two observers.
    let rows = |from: usize, to: usize| RebuiltUse {
        declares: (from..to).map(|i| row(&format!("/b/a/f{i:03}.h"), 0, 0, 1, 0)).collect(),
        ..RebuiltUse::default()
    };
    add(&mut r, 0, &with(run.verified(0x10), rows(0, 60)));
    add(&mut r, 1, &with(run.verified(0x11), rows(60, 101)));
    let file = lines(&r, "rebuilt file");
    assert_eq!(file.len(), 101, "100 lines and the `more` line");
    assert_eq!(file[100], "rebuilt file: 1 more (see the report)");
    // 21 hinted files in `mismatch` observers (at most 16 per shard).
    let names = |from: usize, to: usize| -> Vec<String> {
        (from..to).map(|i| format!("/b/u{i:02}.cpp")).collect()
    };
    add(&mut r, 2, &with(run.mismatch(0x12), hints(&names(0, 16))));
    add(&mut r, 3, &with(run.mismatch(0x13), hints(&names(16, 21))));
    let hint = lines(&r, "hint:");
    assert_eq!(hint.len(), 21);
    assert_eq!(hint[20], "hint: 1 more (see the report)");
}

#[test]
fn an_index_out_of_range_makes_the_run_incomplete() {
    let run = run();
    let mut r = run.report();
    add(&mut r, 0, &with(run.verified(0xa0), relied(&[2])));
    assert_eq!(count(&r, State::Failed), 1);
    assert_eq!(r.verdict(), RunVerdict::Incomplete);
    assert!(
        r.error_lines().contains("the shard's rebuilt_use names rebuilt entry 2; the run has 2"),
        "{}",
        r.error_lines()
    );

    let mut r = run.report();
    let bad = RebuiltUse { declares: vec![row("/b/a/x.h", 1, 1, 0, 0)], ..RebuiltUse::default() };
    add(&mut r, 0, &with(run.verified(0xa0), bad));
    assert_eq!(r.verdict(), RunVerdict::Incomplete);
    assert!(
        r.error_lines().contains("the shard's rebuilt_use names rule 1; the run has 1"),
        "{}",
        r.error_lines()
    );
}

/// P0: a run with no rebuilt entry and no hint has no `"rebuilt"` member
/// and no line of it.
#[test]
fn no_list_and_no_hint_no_member() {
    let run = Run::new(vec![rule(KeyKind::Namespace, "n", "m")], None);
    let mut r = run.report();
    add(&mut r, 0, &run.verified(0xa0));
    assert!(!json(&r).contains("\"rebuilt\""), "{}", json(&r));
    assert!(!r.to_text().contains("rebuilt"), "{}", r.to_text());
    // A hint alone makes the member.
    let mut r = run.report();
    add(&mut r, 0, &with(run.verified(0xa0), hints(&["/b/u.cpp".to_owned()])));
    assert!(
        json(&r).contains(r#""rebuilt":{"entries":[],"declares":[],"hints":[{"#),
        "{}",
        json(&r)
    );
    let _ = d(0);
}

fn with_cuts(mut s: Shard, cuts: Vec<slip_model::ownership::ReadOnlyCut>, cuts_more: u64) -> Shard {
    s.read_only_cuts = Some(slip_model::ownership::ReadOnlyCuts { cuts, cuts_more });
    s.validate().expect("a valid shard");
    s
}

#[test]
fn read_only_cuts_text_and_json_folding() {
    use slip_model::ownership::ReadOnlyCut;

    let run = run();
    let cut = || {
        vec![ReadOnlyCut {
            file: b"/vendor/gtest/gtest-printers.h".to_vec(),
            entered: vec![b"/s/gtest/internal/custom/gtest-printers.h".to_vec()],
            entered_more: 0,
            tainted: vec![b"/s/llvm/ADT/bit.h".to_vec()],
            tainted_more: 0,
        }]
    };

    // No cuts -> neither JSON member nor text line.
    let mut r = run.report();
    add(&mut r, 0, &run.verified(0xa0));
    assert_eq!(r.verdict(), RunVerdict::Verified);
    assert!(!json(&r).contains("read_only_cuts"), "{}", json(&r));
    assert!(lines(&r, "note: read-only includer").is_empty());

    // Verified observer with a cut -> run verdict STAYS Verified (SF2 Q1),
    // JSON has affected_observers=0 and numeric more counts, text has NO false hint!
    let mut r = run.report();
    add(&mut r, 0, &with_cuts(run.verified(0xa0), cut(), 0));
    assert_eq!(r.verdict(), RunVerdict::Verified, "a cut must never change a verified run verdict");
    assert!(lines(&r, "note: read-only includer").is_empty(), "{}", r.to_text());
    let j = json(&r);
    assert!(
        j.contains(r#""read_only_cuts":{"cuts":[{"file":"/vendor/gtest/gtest-printers.h""#)
            && j.contains(r#""entered_more":0"#)
            && j.contains(r#""tainted_more":0"#)
            && j.contains(r#""observers":1,"affected_observers":0"#)
            && j.contains(r#""cuts_more":0}"#),
        "{j}"
    );

    // Mismatch observer -> fires MF1 safe conditional note naming cutter, entered,
    // WP-180 tainted, "may explain", --rebuilt, --owned, and the required safety condition!
    let mut r = run.report();
    add(&mut r, 0, &with_cuts(run.verified(0xa0), cut(), 0));
    add(&mut r, 1, &with_cuts(run.mismatch(0xa1), cut(), 0));
    assert_eq!(
        lines(&r, "note: read-only includer"),
        [
            "note: read-only includer /vendor/gtest/gtest-printers.h made owned or rebuilt header(s) \
          read-only in 1 observer(s) (first /m/a1.cc; entered: \
          /s/gtest/internal/custom/gtest-printers.h; WP-180 tainted: /s/llvm/ADT/bit.h); this cut \
          may explain the mismatch — pass --rebuilt /vendor/gtest/gtest-printers.h (or its \
          directory) if compiled from source in every binary that holds its names, or add it (or \
          its directory) to --owned if Slip may edit it and rename its entities (in either case, \
          only if no binary outside this run was compiled against it or that directory)"
        ],
        "{}",
        r.to_text()
    );
    let j = json(&r);
    assert!(j.contains(r#""observers":2,"affected_observers":1,"first":"/m/a1.cc""#), "{j}");

    // Stale observer (even if Verified) -> note fires!
    let mut r = run.report();
    let v = run.verdict(VerdictKind::Verified);
    add(&mut r, 0, &with_cuts(run.ok(0xa0, v, &[], &[used(0, 0, 1)]), cut(), 0));
    assert_eq!(lines(&r, "note: read-only includer").len(), 1, "{}", r.to_text());

    // Unverifiable observer -> no text note, JSON has affected_observers=0.
    let mut r = run.report();
    add(&mut r, 0, &with_cuts(run.unverifiable(0xa0, "post-image: x"), cut(), 0));
    assert!(lines(&r, "note: read-only includer").is_empty(), "{}", r.to_text());

    // WA2: cap at 20 text lines + `cuts_more` from 16-cutter shard cap + exact `+N more` on files
    // (never `+12+ more`).
    let mut cap_run = self::run();
    cap_run.plan_observers = 2;
    let mut r = cap_run.report();
    let full16_entered: Vec<Vec<u8>> =
        (0..16).map(|j| format!("/s/e{j:02}.h").into_bytes()).collect();
    let batch1: Vec<ReadOnlyCut> = (0..16)
        .map(|i| ReadOnlyCut {
            file: format!("/v/c{i:02}.h").into_bytes(),
            entered: full16_entered.clone(),
            entered_more: 4,
            tainted: Vec::new(),
            tainted_more: 0,
        })
        .collect();
    let batch2: Vec<ReadOnlyCut> = (16..21)
        .map(|i| ReadOnlyCut {
            file: format!("/v/c{i:02}.h").into_bytes(),
            entered: Vec::new(),
            entered_more: 0,
            tainted: vec![b"/s/t.h".to_vec()],
            tainted_more: 0,
        })
        .collect();
    add(&mut r, 0, &with_cuts(cap_run.mismatch(0x10), batch1, 2));
    add(&mut r, 1, &with_cuts(cap_run.mismatch(0x11), batch2, 0));
    let notes = lines(&r, "note: read-only includer");
    assert_eq!(notes.len(), 21, "{notes:?}");
    // 16 recorded + 4 omitted = 20 total; 4 shown -> exact "+16 more" (not "+12+ more").
    assert!(notes[0].contains("+16 more)"), "{}", notes[0]);
    assert!(!notes[0].contains("+12+ more"), "{}", notes[0]);
    // 21 distinct cutters (1 past 20) + 2 omitted at shard cap (`cuts_more=2`) = 3 more.
    assert_eq!(notes[20], "note: read-only includer: 3 more (see the report)");
    let j = json(&r);
    assert!(j.contains(r#""entered_more":4"#), "{j}");
    assert!(j.contains(r#""cuts_more":2}"#), "{j}");

    // No rules -> shard with read_only_cuts is refused (Incomplete).
    let no_rules = Run::new(vec![], None);
    let mut r = no_rules.report();
    add(&mut r, 0, &with_cuts(no_rules.verified(0xa0), cut(), 0));
    assert_eq!(r.verdict(), RunVerdict::Incomplete);
    assert!(
        r.error_lines().contains("the shard has a read_only_cuts section and the run has no rule"),
        "{}",
        r.error_lines()
    );
}

/// SF2 (Q3) + WA2: folding `entered_more`, `tainted_more`, and `cuts_more` across
/// shards MUST be order-independent (max across observers, never last-wins).
#[test]
fn read_only_cuts_order_independent_more_counts() {
    use slip_model::ownership::ReadOnlyCut;

    let mut base = run();
    base.plan_observers = 2;
    let full_e: Vec<Vec<u8>> = (0..16).map(|j| format!("/s/e{j:02}.h").into_bytes()).collect();
    let full_t: Vec<Vec<u8>> = (0..16).map(|j| format!("/s/t{j:02}.h").into_bytes()).collect();
    let heavy_cuts: Vec<ReadOnlyCut> = (0..16)
        .map(|i| ReadOnlyCut {
            file: format!("/v/c{i:02}.h").into_bytes(),
            entered: full_e.clone(),
            entered_more: if i == 0 { 4 } else { 0 },
            tainted: if i == 0 { full_t.clone() } else { Vec::new() },
            tainted_more: if i == 0 { 3 } else { 0 },
        })
        .collect();
    let light_cuts = vec![ReadOnlyCut {
        file: b"/v/c00.h".to_vec(),
        entered: vec![b"/s/e00.h".to_vec()],
        entered_more: 0,
        tainted: vec![b"/s/t00.h".to_vec()],
        tainted_more: 0,
    }];
    let s0 = with_cuts(base.mismatch(0x20), heavy_cuts, 2);
    let s1 = with_cuts(base.mismatch(0x21), light_cuts, 0);

    // Forward order: heavy (pos 0) then light (pos 1).
    let mut fwd = base.report();
    add(&mut fwd, 0, &s0);
    add(&mut fwd, 1, &s1);

    // Reverse arrival order: light (pos 1) then heavy (pos 0).
    let mut rev = base.report();
    add(&mut rev, 1, &s1);
    add(&mut rev, 0, &s0);

    let j_fwd = json(&fwd);
    let j_rev = json(&rev);
    assert_eq!(j_fwd, j_rev, "read_only_cuts JSON must not depend on shard arrival order");
    assert_eq!(
        fwd.to_text(),
        rev.to_text(),
        "read_only_cuts text must not depend on arrival order"
    );
    assert!(j_fwd.contains(r#""entered_more":4"#), "{j_fwd}");
    assert!(j_fwd.contains(r#""tainted_more":3"#), "{j_fwd}");
    assert!(j_fwd.contains(r#""cuts_more":2}"#), "{j_fwd}");
    let notes = lines(&fwd, "note: read-only includer");
    assert!(notes[0].contains("+16 more"), "{}", notes[0]);
    assert!(notes[0].contains("+15 more"), "{}", notes[0]);
    assert_eq!(notes[16], "note: read-only includer: 2 more (see the report)");

    // Verified observer with cuts_more=5 + mismatch observer with cuts_more=1:
    // JSON reports max across all shards (5), text reports affected cuts_more (1).
    let s_ver = with_cuts(
        base.verified(0x30),
        (0..16)
            .map(|i| ReadOnlyCut {
                file: format!("/v/c{i:02}.h").into_bytes(),
                entered: vec![b"/s/e00.h".to_vec()],
                ..ReadOnlyCut::default()
            })
            .collect(),
        5,
    );
    let s_mis = with_cuts(
        base.mismatch(0x31),
        (0..16)
            .map(|i| ReadOnlyCut {
                file: format!("/v/c{i:02}.h").into_bytes(),
                entered: vec![b"/s/e00.h".to_vec()],
                ..ReadOnlyCut::default()
            })
            .collect(),
        1,
    );
    let mut r = base.report();
    add(&mut r, 0, &s_ver);
    add(&mut r, 1, &s_mis);
    assert!(json(&r).contains(r#""cuts_more":5}"#), "{}", json(&r));
    let notes = lines(&r, "note: read-only includer");
    assert_eq!(
        notes.last().map(String::as_str),
        Some("note: read-only includer: 1 more (see the report)")
    );
}

/// WA4: an explicit `--readonly` cutter (file or directory) must NOT be advised
/// `--rebuilt` or `--owned`; instead it states it is read-only by the user's
/// `--readonly` choice. An implicit read-only cutter in the same run still gets
/// the conditional `--rebuilt`/`--owned` advice.
#[test]
fn read_only_cuts_explicit_readonly_suppresses_rebuilt_advice() {
    use slip_model::ownership::ReadOnlyCut;

    let files = Ownership {
        owned: vec![b"/s".to_vec()],
        readonly: vec![b"/ro/dir".to_vec(), b"/ro_file/dep.h".to_vec()],
        rebuilt: Vec::new(),
    };
    let mut run = Run::new(vec![rule(KeyKind::Namespace, "old", "fresh")], None);
    run.declared = run.declared.clone().with_files(Some(files));
    let cuts = vec![
        ReadOnlyCut {
            file: b"/implicit/dep.h".to_vec(),
            entered: vec![b"/s/a.h".to_vec()],
            ..ReadOnlyCut::default()
        },
        ReadOnlyCut {
            file: b"/ro/dir/sub.h".to_vec(),
            entered: vec![b"/s/b.h".to_vec()],
            ..ReadOnlyCut::default()
        },
        ReadOnlyCut {
            file: b"/ro_file/dep.h".to_vec(),
            entered: vec![b"/s/c.h".to_vec()],
            ..ReadOnlyCut::default()
        },
    ];
    let mut r = run.report();
    add(&mut r, 0, &with_cuts(run.mismatch(0xb0), cuts, 0));
    let notes = lines(&r, "note: read-only includer");
    assert_eq!(notes.len(), 3, "{}", r.to_text());
    // Implicit cutter: conditional advice with safety condition.
    assert!(notes[0].contains("/implicit/dep.h"), "{}", notes[0]);
    assert!(notes[0].contains("--rebuilt /implicit/dep.h"), "{}", notes[0]);
    assert!(
        notes[0].contains("only if no binary outside this run was compiled against it"),
        "{}",
        notes[0]
    );
    // Explicit `--readonly` directory and file: NO --rebuilt, NO --owned.
    for (idx, expected) in [
        (
            1,
            "note: read-only includer /ro/dir/sub.h made owned or rebuilt header(s) read-only in \
             1 observer(s) (first /m/b0.cc; entered: /s/b.h); this cut may explain the mismatch \
             (read-only by your --readonly choice)",
        ),
        (
            2,
            "note: read-only includer /ro_file/dep.h made owned or rebuilt header(s) read-only in \
             1 observer(s) (first /m/b0.cc; entered: /s/c.h); this cut may explain the mismatch \
             (read-only by your --readonly choice)",
        ),
    ] {
        assert_eq!(notes[idx], expected, "{}", r.to_text());
        assert!(!notes[idx].contains("--rebuilt"), "{}", notes[idx]);
        assert!(!notes[idx].contains("--owned"), "{}", notes[idx]);
    }
}
