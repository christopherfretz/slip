//! Review probe: each `one_sided_derived` text line names the side its
//! entry is on (a mutant that prints the other side's name must fail).

use slip_model::declared::Declared;
use slip_model::digests::{Digests, SCHEME, tu_digest};
use slip_model::names::Names;
use slip_model::verdict::{
    OneSidedDerived, OneSidedDerivedSection, OneSidedSide, Verdict, VerdictKind,
};
use slip_model::{Binding, Counter, Digest, Outcome, Phase, Shard, Status};
use slip_verify::run::{Header, MapShard, Report};

fn d(n: u8) -> Digest {
    Digest([n; 32])
}

fn shard(obs: u8, only_pre: u64, only_post: u64, entries: Vec<OneSidedDerived>) -> Shard {
    let names = [
        "verify.findings.changed",
        "verify.findings.removed",
        "verify.findings.added",
        "verify.findings.indeterminate",
        "verify.findings.derived_changed",
        "verify.findings.derived_indeterminate",
        "verify.findings.derived_only_pre",
        "verify.findings.derived_only_post",
        "verify.findings",
    ];
    let mut counters: Vec<Counter> =
        names.iter().map(|n| Counter { name: (*n).to_owned(), value: 0 }).collect();
    counters.sort();
    let s = Shard {
        observer: d(obs),
        phase: Phase::Verify,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: Some(vec![]),
        counters,
        digests: Some(Digests { scheme: SCHEME, tu: tu_digest(&[]), groups: vec![], alt: None }),
        verdict: Some(Verdict {
            kind: VerdictKind::Verified,
            pre: Digest([0x70; 32]),
            rules: d(0x03),
            reason: String::new(),
            only_pre,
            only_post,
            used: vec![],
            total: 0,
            findings: vec![],
        }),
        edits: None,
        binding: Some(Binding { overlay: None, declared: Digest([0x02; 32]), pre: 0 }),
        rule_use: None,
        spellings: None,
        names: Some(Names::default()),
        negatives: None,
        found: None,
        rebuilt_use: None,
        surplus: None,
        existing_use: None,
        ownership: None,
        token_use: None,
        watched_rows: None,
        facts: None,
        consulted: None,
        relaxed: None,
        owned_lists: None,
        ownership_pending: None,
        pins: None,
        cmdline_skipped: None,
        read_only_cuts: None,
        made_by: None,
        by_outcome: None,
        one_sided_derived: Some(OneSidedDerivedSection { entries }),
    };
    s.validate().expect("a valid shard");
    s
}

#[test]
fn zz_one_sided_text_line_names_its_own_side() {
    let entry = |side, k, name: &str| OneSidedDerived {
        side,
        key: d(k),
        file: b"/src/tu.cpp".to_vec(),
        name: name.to_owned(),
        site_file: b"/src/h.h".to_vec(),
        line: 3,
        column: 1,
    };
    let s = shard(
        1,
        1,
        1,
        vec![
            entry(OneSidedSide::Pre, 0x11, "PreOnly<int>"),
            entry(OneSidedSide::Post, 0x22, "PostOnly<int>"),
        ],
    );
    let header = Header {
        plan: d(0x01),
        round: 1,
        declared: d(0x02),
        rules: d(0x03),
        image: vec![],
        limit: 64,
        locate: 16,
        plan_observers: 1,
        run: b"/store/runs/0001.run".to_vec(),
    };
    let mut r = Report::new(header, &Declared::none());
    r.add_at(
        0,
        &d(1),
        b"/src/a.cpp",
        Some(&s),
        Some(MapShard::Read { status: Status::Ok, id: Digest([0x70; 32]) }),
    );
    let text = r.to_text();
    let pre_line = text.lines().find(|l| l.contains("PreOnly<int>")).expect("a PreOnly line");
    let post_line = text.lines().find(|l| l.contains("PostOnly<int>")).expect("a PostOnly line");
    assert!(pre_line.starts_with("one_sided_derived only_pre "), "{pre_line}\n{text}");
    assert!(post_line.starts_with("one_sided_derived only_post "), "{post_line}\n{text}");
}
