//! Survey fold aggregator, census record and 12-section report tests
//! (`docs/design/09-namespace-migration.md` §11.1, `spec/migrate.md` §10, WP-192).
//!
//! Includes targeted mutation-killing tests for:
//! - Mutation 1: read-only user of a mover reported (while read-only user of a stayer is not).
//! - Mutation 2: S2 entity defined in another observer is NOT listed in S2 / declared-never-defined.
//! - Mutation 3: uncovered range parsed by at least one observer is dropped by per-file intersection.
//! - Mutation 6: any WP-192 fact blob stored under a digest other than `BLAKE3(bytes)` is rejected.

use std::collections::{BTreeMap, BTreeSet};

use slip_model::digests::Digests;
use slip_model::hash::content_digest;
use slip_model::json;
use slip_model::keys::KeyKind;
use slip_model::migrate::{
    AdlUseEntry, AdlUseHow, AdlUsesFact, DefinedFact, FACT_KIND_MEMBERS, FACT_KIND_READING,
    FactBlob, FactRow, Facts, GeneratedFact, MacroBodyToken, MacroExpansionObs, MacroNameEntry,
    MacroNamesFact, MemberUnit, MembersFact, MigrateRule, NamespaceOpening, OpeningRole,
    OwnershipEntry, OwnershipFact, Policy, ReadInstance, ReadOnlyRefEntry, ReadOnlyRefsFact,
    ReadingFact, RootEntitiesFact, RootEntityEntry, StringsRttiEntry, StringsRttiFact,
    StringsRttiKind, UncoveredCause, UncoveredFact, UncoveredRange,
};
use slip_model::{Counter, Digest, Outcome, Phase, Shard, Status};
use slip_reduce::Shards;
use slip_reduce::fold::{Derived, FoldError, FoldOptions, NoFiles, Wraps, fold};
use slip_reduce::survey::{
    CENSUS_JSON_FORMAT, GeneratedKind, MacroVoteStatus, SURVEY_JSON_FORMAT, SurveyCollector,
    SurveyHandle, build_report, collect_census,
};

fn d(n: u8) -> Digest {
    Digest([n; 32])
}

/// The run's ownership for synthetic shards: nothing owned, so the fold asks for no
/// `ReadingFact` (WP-193 K2; as `fold.rs`'s tests).
fn no_owned() -> slip_model::transform::Ownership {
    slip_model::transform::Ownership {
        owned: Vec::new(),
        readonly: vec![b"/".to_vec()],
        rebuilt: Vec::new(),
    }
}

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

struct VecShards {
    items: Vec<(Digest, String, Option<Vec<u8>>)>,
}

impl Shards for VecShards {
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(self.items[index].2.clone())
    }
    fn len(&self) -> usize {
        self.items.len()
    }
    fn observer(&self, index: usize) -> Digest {
        self.items[index].0
    }
    fn observer_file(&self, index: usize) -> Option<String> {
        Some(self.items[index].1.clone())
    }
}

fn make_shard(observer: Digest, mut facts: Facts, counters: Vec<Counter>) -> Vec<u8> {
    facts.blobs.sort();
    facts.blobs.dedup();
    let mut counters = counters;
    counters.sort_by(|a, b| a.name.cmp(&b.name));
    Shard {
        observer,
        phase: Phase::Map,
        round: 0,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: Some(Vec::new()),
        counters,
        digests: Some(Digests {
            scheme: slip_model::digests::SCHEME,
            alt: None,
            tu: slip_model::digests::tu_digest(&[]),
            groups: vec![],
        }),
        verdict: None,
        edits: None,
        binding: None,
        rule_use: None,
        spellings: None,
        names: Some(slip_model::names::Names { units: vec![], notes: vec![] }),
        negatives: None,
        found: None,
        rebuilt_use: None,
        surplus: None,
        existing_use: None,
        ownership: None,
        token_use: None,
        watched_rows: None,
        facts: Some(facts),
        consulted: None,
        relaxed: None,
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
    }
    .to_bytes()
}

/// WP-193 K2/K3: `rows` with a `ReadingFact` when they record namespace openings and
/// have none, as the extract writes one for every owned file it reads (the fold refuses
/// a blob with an opening and no reading): each opening gets a name range at its offset
/// when it has none, and one instance holds one complete, spelled role row per opening
/// (as `fold.rs`'s tests' `with_reading`, for these single-component openings).
fn with_reading(rows: Vec<FactRow>) -> Vec<FactRow> {
    if rows.iter().any(|r| r.kind == FACT_KIND_READING) {
        return rows;
    }
    let Some(members) = rows.iter().find(|r| r.kind == FACT_KIND_MEMBERS) else {
        return rows;
    };
    let mut fact = MembersFact::from_bytes(&members.payload).expect("members row");
    if fact.openings.is_empty() {
        return rows;
    }
    for op in &mut fact.openings {
        op.name = op.name.or(Some((op.open_offset, op.open_offset + 1)));
    }
    let paths: Vec<Vec<Vec<u8>>> = fact
        .openings
        .iter()
        .map(|op| op.namespace_path.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut roles: Vec<OpeningRole> = fact
        .openings
        .iter()
        .map(|op| OpeningRole {
            open: op.open_offset,
            component: (0, 1),
            path: paths.binary_search(&op.namespace_path).unwrap() as u64,
            name: op.name,
            spelled: true,
            inline: op.is_inline,
            in_included_root: op.in_included_root,
            under_from: false,
            complete: None,
        })
        .collect();
    roles.sort_unstable();
    roles.dedup();
    let reading = ReadingFact {
        paths,
        probed_only: false,
        instances: vec![ReadInstance { opaque: false, skipped: Vec::new(), roles }],
    };
    reading.validate().unwrap();
    let mut out: Vec<FactRow> = rows.into_iter().filter(|r| r.kind != FACT_KIND_MEMBERS).collect();
    out.push(fact.into_row());
    out.push(reading.into_row());
    out
}

fn put_blob(blobs: &mut BTreeMap<Digest, Vec<u8>>, file: &[u8], rows: Vec<FactRow>) -> Digest {
    let mut rows = with_reading(rows);
    rows.sort_by_key(|r| r.kind);
    let blob = FactBlob::new(file.to_vec(), rows);
    let bytes = blob.to_bytes();
    let id = content_digest(&bytes);
    blobs.insert(id, bytes);
    id
}

fn basic_opening(lo: u64, hi: u64, key: Digest) -> NamespaceOpening {
    NamespaceOpening {
        macro_placements: Vec::new(),
        namespace_path: vec![b"legacy".to_vec()],
        is_inline: false,
        open_offset: 0,
        body_lo: lo,
        body_hi: hi,
        close_offset: hi + 1,
        name: None,
        members: vec![MemberUnit { lo, hi, key }],
        barriers: vec![],
        has_skipped_group: false,
        in_included_root: false,
        owned_macro: false,
        unkeyed: vec![],
        unnamed: Vec::new(),
    }
}

/// Mutation 1: a read-only user of a mover MUST be reported in section 1 (closure),
/// while a read-only user of a stayer (dependency entity) is NOT reported.
#[test]
#[allow(clippy::too_many_lines, reason = "synthetic ownership + survey facts for closure test")]
fn closure_reports_readonly_user_of_mover_not_stayer() {
    let mut blobs = BTreeMap::new();
    let k_mover = d(1);
    let k_stayer = d(2);

    let b_owned = put_blob(
        &mut blobs,
        b"/proj/src/lib.h",
        vec![
            OwnershipFact {
                entities: vec![
                    OwnershipEntry {
                        key: k_mover,
                        kind: KeyKind::Function,
                        dependency: false,
                        rebuilt_opening: false,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::mover()".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    },
                    OwnershipEntry {
                        key: k_stayer,
                        kind: KeyKind::Function,
                        dependency: true,
                        rebuilt_opening: false,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::dep_stayer()".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    },
                ],
                local: vec![],
            }
            .into_row(),
            DefinedFact {
                defined: vec![k_mover, k_stayer],
                declared_only: vec![],
                declared_only_members: vec![],
            }
            .into_row(),
            MembersFact { outside: vec![], openings: vec![basic_opening(10, 40, k_mover)] }
                .into_row(),
            UncoveredFact { entered_only_via_readonly: false, ranges: vec![] }.into_row(),
        ],
    );
    let b_ro = put_blob(
        &mut blobs,
        b"/proj/dep/client.h",
        vec![
            ReadOnlyRefsFact {
                refs: vec![
                    ReadOnlyRefEntry {
                        key: k_mover,
                        name: "legacy::mover()".to_owned(),
                        line: 12,
                        col: 4,
                    },
                    ReadOnlyRefEntry {
                        key: k_stayer,
                        name: "legacy::dep_stayer()".to_owned(),
                        line: 15,
                        col: 4,
                    },
                ],
            }
            .into_row(),
        ],
    );

    let shards = VecShards {
        items: vec![(
            d(100),
            "/proj/src/a.cpp".to_owned(),
            Some(make_shard(
                d(100),
                Facts { rule: rule(), pp_complete: true, blobs: vec![b_owned, b_ro] },
                vec![
                    Counter { name: "m4.s0.fact_bytes".to_owned(), value: 256 },
                    Counter { name: "m4.s0.directive_table_passes".to_owned(), value: 1 },
                ],
            )),
        )],
    };

    let mut files = BTreeMap::new();
    files.insert(b"/proj/a.h".to_vec(), vec![b' '; 100]);
    files.insert(b"/proj/b.cpp".to_vec(), vec![b' '; 100]);
    let census = collect_census(&shards, Some(b"/proj")).unwrap();
    let handle = SurveyHandle::new();
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.rules.push(Box::new(SurveyCollector::new(handle.clone())));
    let out = fold(&shards, &blobs, &files, &mut opts).unwrap();
    let snap = handle.take().unwrap();
    let report = build_report(&out, &snap, census, &[], Some(b"/proj"));

    assert_eq!(report.closure.readonly_users.len(), 1);
    assert_eq!(report.closure.readonly_users[0].entity, "legacy::mover()");
    assert_eq!(report.closure.readonly_users[0].sites, vec![("dep/client.h".to_owned(), 12, 4)]);

    let text = report.render_text();
    assert!(text.contains("## 1. closure"), "{text}");
    assert!(text.contains("legacy::mover()"), "{text}");
    assert!(text.contains("dep/client.h:12:4"), "{text}");
    assert!(!text.contains("dep/client.h:15:4"), "stayer ref must not appear in closure:\n{text}");
}

/// Mutation 2: an entity declared-only in observer 1 and defined in observer 2
/// MUST NOT be in S2 or listed under `## 3. declared, never defined`.
#[test]
#[allow(clippy::too_many_lines, reason = "two-observer S2 fixture setup and assertions")]
fn s2_defined_in_another_observer_is_not_listed() {
    let mut blobs = BTreeMap::new();
    let k_defined_elsewhere = d(1);
    let k_never_defined = d(2);

    let own = OwnershipFact {
        entities: vec![
            OwnershipEntry {
                key: k_defined_elsewhere,
                kind: KeyKind::Function,
                dependency: false,
                rebuilt_opening: false,
                is_unit: true,
                unit: None,
                designator: None,
                designator_known: true,
                name: "legacy::defined_in_tu2()".to_owned(),
                namespace_path: vec![b"legacy".to_vec()],
            },
            OwnershipEntry {
                key: k_never_defined,
                kind: KeyKind::Function,
                dependency: false,
                rebuilt_opening: false,
                is_unit: true,
                unit: None,
                designator: None,
                designator_known: true,
                name: "legacy::never_defined()".to_owned(),
                namespace_path: vec![b"legacy".to_vec()],
            },
        ],
        local: vec![],
    };
    let mem = MembersFact {
        outside: vec![],
        openings: vec![NamespaceOpening {
            macro_placements: Vec::new(),
            namespace_path: vec![b"legacy".to_vec()],
            is_inline: false,
            open_offset: 0,
            body_lo: 10,
            body_hi: 80,
            close_offset: 81,
            name: None,
            members: vec![
                MemberUnit { lo: 12, hi: 35, key: k_defined_elsewhere },
                MemberUnit { lo: 40, hi: 75, key: k_never_defined },
            ],
            barriers: vec![],
            has_skipped_group: false,
            in_included_root: false,
            owned_macro: false,
            unkeyed: vec![],
            unnamed: Vec::new(),
        }],
    };

    // Observer 1 sees neither defined.
    let b1 = put_blob(
        &mut blobs,
        b"/proj/a.h",
        vec![
            own.clone().into_row(),
            DefinedFact {
                defined: vec![],
                declared_only: vec![k_defined_elsewhere, k_never_defined],
                declared_only_members: vec![],
            }
            .into_row(),
            mem.clone().into_row(),
            UncoveredFact { entered_only_via_readonly: false, ranges: vec![] }.into_row(),
        ],
    );
    // Observer 2 defines `k_defined_elsewhere`.
    let b2 = put_blob(
        &mut blobs,
        b"/proj/b.cpp",
        vec![
            own.into_row(),
            DefinedFact {
                defined: vec![k_defined_elsewhere],
                declared_only: vec![k_never_defined],
                declared_only_members: vec![],
            }
            .into_row(),
            mem.into_row(),
            UncoveredFact { entered_only_via_readonly: false, ranges: vec![] }.into_row(),
        ],
    );

    let shards = VecShards {
        items: vec![
            (
                d(101),
                "/proj/a.cpp".to_owned(),
                Some(make_shard(
                    d(101),
                    Facts { rule: rule(), pp_complete: true, blobs: vec![b1] },
                    vec![],
                )),
            ),
            (
                d(102),
                "/proj/b.cpp".to_owned(),
                Some(make_shard(
                    d(102),
                    Facts { rule: rule(), pp_complete: true, blobs: vec![b2] },
                    vec![],
                )),
            ),
        ],
    };

    let mut files = BTreeMap::new();
    files.insert(b"/proj/a.h".to_vec(), vec![b' '; 100]);
    files.insert(b"/proj/b.cpp".to_vec(), vec![b' '; 100]);
    let census = collect_census(&shards, Some(b"/proj")).unwrap();
    let handle = SurveyHandle::new();
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.rules.push(Box::new(SurveyCollector::new(handle.clone())));
    let out = fold(&shards, &blobs, &files, &mut opts).unwrap();
    let snap = handle.take().unwrap();
    let report = build_report(&out, &snap, census, &[], Some(b"/proj"));

    assert_eq!(
        report.declared_never_defined.s2_functions_and_vars,
        vec!["legacy::never_defined()"]
    );
    assert!(
        !report
            .declared_never_defined
            .s2_functions_and_vars
            .iter()
            .any(|e| e.contains("defined_in_tu2")),
        "entity defined in observer 2 must not be in S2: {:?}",
        report.declared_never_defined
    );
}

/// Mutation 3: an uncovered range in observer 1 that observer 2 parsed (empty
/// `UncoveredFact` or disjoint range) MUST NOT be reported in `## 7. uncovered`.
#[test]
#[allow(clippy::too_many_lines, reason = "multi-observer uncovered-range intersection fixture")]
fn uncovered_range_parsed_by_one_observer_is_not_reported() {
    let mut blobs = BTreeMap::new();
    let k_foo = d(1);

    let base_rows = || {
        vec![
            OwnershipFact {
                entities: vec![OwnershipEntry {
                    key: k_foo,
                    kind: KeyKind::Class,
                    dependency: false,
                    rebuilt_opening: false,
                    is_unit: true,
                    unit: None,
                    designator: None,
                    designator_known: true,
                    name: "legacy::Foo".to_owned(),
                    namespace_path: vec![b"legacy".to_vec()],
                }],
                local: vec![],
            }
            .into_row(),
            DefinedFact {
                defined: vec![k_foo],
                declared_only: vec![],
                declared_only_members: vec![],
            }
            .into_row(),
            MembersFact { outside: vec![], openings: vec![basic_opening(10, 40, k_foo)] }
                .into_row(),
        ]
    };

    // Observer 1 has two skipped ranges: [100, 150) (parsed by obs 2) and [200, 260) (skipped by both).
    let mut r1 = base_rows();
    r1.push(
        UncoveredFact {
            entered_only_via_readonly: false,
            ranges: vec![
                UncoveredRange {
                    lo: 100,
                    hi: 150,
                    cause: UncoveredCause::SkippedGroup,
                    context_unit: None,
                    tokens: vec![b"Foo".to_vec()],
                },
                UncoveredRange {
                    lo: 200,
                    hi: 260,
                    cause: UncoveredCause::SkippedGroup,
                    context_unit: None,
                    tokens: vec![b"Foo".to_vec()],
                },
            ],
        }
        .into_row(),
    );
    let b1 = put_blob(&mut blobs, b"/proj/src/shared.h", r1);

    // Observer 2 parses [100, 150), skips [220, 260) and [300, 350) (which observer 1 parsed).
    // Giving each observer an uncovered range the other parsed guarantees that neither observer's
    // raw list equals the intersection `[220, 260)`, regardless of content-digest sort order.
    let mut r2 = base_rows();
    r2.push(
        UncoveredFact {
            entered_only_via_readonly: false,
            ranges: vec![
                UncoveredRange {
                    lo: 220,
                    hi: 260,
                    cause: UncoveredCause::SkippedGroup,
                    context_unit: None,
                    tokens: vec![b"Foo".to_vec()],
                },
                UncoveredRange {
                    lo: 300,
                    hi: 350,
                    cause: UncoveredCause::SkippedGroup,
                    context_unit: None,
                    tokens: vec![b"Baz".to_vec()],
                },
            ],
        }
        .into_row(),
    );
    let b2 = put_blob(&mut blobs, b"/proj/src/shared.h", r2);

    let shards = VecShards {
        items: vec![
            (
                d(101),
                "/proj/src/tu1.cpp".to_owned(),
                Some(make_shard(
                    d(101),
                    Facts { rule: rule(), pp_complete: true, blobs: vec![b1] },
                    vec![],
                )),
            ),
            (
                d(102),
                "/proj/src/tu2.cpp".to_owned(),
                Some(make_shard(
                    d(102),
                    Facts { rule: rule(), pp_complete: true, blobs: vec![b2] },
                    vec![],
                )),
            ),
        ],
    };

    let mut files = BTreeMap::new();
    files.insert(b"/proj/a.h".to_vec(), vec![b' '; 100]);
    files.insert(b"/proj/b.cpp".to_vec(), vec![b' '; 100]);
    let census = collect_census(&shards, Some(b"/proj")).unwrap();
    let handle = SurveyHandle::new();
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.rules.push(Box::new(SurveyCollector::new(handle.clone())));
    let out = fold(&shards, &blobs, &files, &mut opts).unwrap();
    let snap = handle.take().unwrap();
    let report = build_report(&out, &snap, census, &[], Some(b"/proj"));

    // Only the intersection [220, 260) remains; [100, 150) is gone!
    assert_eq!(report.uncovered.ranges.len(), 1, "{:?}", report.uncovered.ranges);
    assert_eq!(report.uncovered.ranges[0].lo, 220);
    assert_eq!(report.uncovered.ranges[0].hi, 260);
    assert_eq!(report.uncovered.by_dir.len(), 1);
    assert_eq!(report.uncovered.by_dir[0].dir, "src");
    assert_eq!(report.uncovered.by_dir[0].bytes, 40);
}

/// Mutation 6: a WP-192 fact blob stored under a digest other than its content
/// digest MUST be rejected by `fold`.
#[test]
fn survey_fact_blob_named_by_wrong_digest_is_rejected() {
    let mut blobs = BTreeMap::new();
    let blob = FactBlob::new(
        b"/proj/src/a.h".to_vec(),
        vec![
            StringsRttiFact {
                entries: vec![StringsRttiEntry {
                    lo: 1,
                    hi: 10,
                    line: 1,
                    col: 1,
                    kind: StringsRttiKind::TypeidName,
                    text: "typeid(x).name()".to_owned(),
                }],
            }
            .into_row(),
        ],
    );
    let bytes = blob.to_bytes();
    let real_id = content_digest(&bytes);
    let wrong_id = d(0xee);
    assert_ne!(real_id, wrong_id);
    blobs.insert(wrong_id, bytes);

    let shards = VecShards {
        items: vec![(
            d(100),
            "/proj/src/a.cpp".to_owned(),
            Some(make_shard(
                d(100),
                Facts { rule: rule(), pp_complete: true, blobs: vec![wrong_id] },
                vec![],
            )),
        )],
    };

    let handle = SurveyHandle::new();
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.rules.push(Box::new(SurveyCollector::new(handle)));
    let err = fold(&shards, &blobs, &NoFiles, &mut opts).unwrap_err();
    match err {
        FoldError::BadBlob { blob, detail } => {
            assert_eq!(blob, wrong_id);
            assert!(detail.contains("hash to"), "{detail}");
        }
        other => panic!("expected BadBlob digest mismatch, got {other:?}"),
    }
}

/// Full 12-section report test verifying fixed heading order, `pending` lines,
/// macro audit, generated files, strings/RTTI, operator bridges, unread files,
/// census (`slip.census.v1`), and `--format json` (`slip.survey.v1`).
#[test]
#[allow(clippy::too_many_lines, reason = "end-to-end 12-section text and JSON report assertions")]
fn full_12_section_report_text_and_json() {
    let mut blobs = BTreeMap::new();
    let k_enum = d(1);
    let k_op_or = d(2);
    let k_mover = d(3);
    let k_stayer_s3 = d(4);
    let k_fwd_class = d(5);

    let b_owned = put_blob(
        &mut blobs,
        b"/proj/src/flags.h",
        vec![
            OwnershipFact {
                entities: vec![
                    OwnershipEntry {
                        key: k_enum,
                        kind: KeyKind::Enumeration,
                        dependency: false,
                        rebuilt_opening: false,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::Flags".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    },
                    OwnershipEntry {
                        key: k_op_or,
                        kind: KeyKind::Function,
                        dependency: true,
                        rebuilt_opening: false,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::operator|".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    },
                    OwnershipEntry {
                        key: k_mover,
                        kind: KeyKind::Function,
                        dependency: false,
                        rebuilt_opening: false,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::work()".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    },
                    OwnershipEntry {
                        key: k_stayer_s3,
                        kind: KeyKind::Function,
                        dependency: false,
                        rebuilt_opening: false,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::pinned()".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    },
                    OwnershipEntry {
                        key: k_fwd_class,
                        kind: KeyKind::Class,
                        dependency: false,
                        rebuilt_opening: false,
                        is_unit: true,
                        unit: None,
                        designator: None,
                        designator_known: true,
                        name: "legacy::Opaque".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                    },
                ],
                local: vec![],
            }
            .into_row(),
            DefinedFact {
                defined: vec![k_enum, k_op_or, k_mover, k_stayer_s3],
                declared_only: vec![k_fwd_class],
                declared_only_members: vec![],
            }
            .into_row(),
            MembersFact {
                outside: vec![],
                openings: vec![NamespaceOpening {
                    macro_placements: Vec::new(),
                    namespace_path: vec![b"legacy".to_vec()],
                    is_inline: false,
                    open_offset: 0,
                    body_lo: 10,
                    body_hi: 200,
                    close_offset: 201,
                    name: None,
                    members: vec![
                        MemberUnit { lo: 12, hi: 30, key: k_enum },
                        MemberUnit { lo: 35, hi: 70, key: k_mover },
                        MemberUnit { lo: 75, hi: 110, key: k_stayer_s3 },
                        MemberUnit { lo: 115, hi: 150, key: k_fwd_class },
                    ],
                    barriers: vec![],
                    has_skipped_group: false,
                    in_included_root: false,
                    owned_macro: false,
                    unkeyed: vec![],
                    unnamed: Vec::new(),
                }],
            }
            .into_row(),
            RootEntitiesFact {
                entities: vec![
                    RootEntityEntry {
                        key: k_enum,
                        unit: k_enum,
                        kind: KeyKind::Enumeration,
                        ident: b"Flags".to_vec(),
                        name: "legacy::Flags".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                        is_hidden_friend: false,
                        is_defined: true,
                    },
                    RootEntityEntry {
                        key: k_fwd_class,
                        unit: k_fwd_class,
                        kind: KeyKind::Class,
                        ident: b"Opaque".to_vec(),
                        name: "legacy::Opaque".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                        is_hidden_friend: false,
                        is_defined: false,
                    },
                ],
                dest_chain_writes: vec![],
            }
            .into_row(),
            AdlUsesFact {
                uses: vec![AdlUseEntry {
                    callee: k_op_or,
                    callee_name: "legacy::operator|".to_owned(),
                    is_operator: true,
                    how: AdlUseHow::Adl,
                    op_spelling: "operator|".to_owned(),
                    assoc_unknown: false,
                    assoc_entities: vec![k_enum],
                    assoc_namespaces: vec![vec![b"legacy".to_vec()]],
                }],
            }
            .into_row(),
            MacroNamesFact {
                macros: vec![
                    MacroNameEntry {
                        name: b"CALL_WORK".to_vec(),
                        def_lo: 1,
                        def_hi: 30,
                        is_readonly: false,
                        is_crossing: true,
                        body_tokens: vec![MacroBodyToken {
                            lo: 15,
                            hi: 21,
                            spelling: b"legacy".to_vec(),
                        }],
                        expansion_count: 1,
                        expansions: vec![MacroExpansionObs {
                            referents: vec![k_mover],
                            context_unit: None,
                            qualified: true,
                        }],
                    },
                    MacroNameEntry {
                        name: b"WRAP_WORK".to_vec(),
                        def_lo: 40,
                        def_hi: 70,
                        is_readonly: false,
                        is_crossing: false,
                        body_tokens: vec![MacroBodyToken {
                            lo: 50,
                            hi: 56,
                            spelling: b"legacy".to_vec(),
                        }],
                        expansion_count: 1,
                        expansions: vec![MacroExpansionObs {
                            referents: vec![k_mover],
                            context_unit: None,
                            qualified: true,
                        }],
                    },
                ],
            }
            .into_row(),
            StringsRttiFact {
                entries: vec![StringsRttiEntry {
                    lo: 10,
                    hi: 35,
                    line: 9,
                    col: 5,
                    kind: StringsRttiKind::TypeidName,
                    text: "typeid(legacy::Flags).name()".to_owned(),
                }],
            }
            .into_row(),
            UncoveredFact { entered_only_via_readonly: false, ranges: vec![] }.into_row(),
        ],
    );

    let b_gen = put_blob(
        &mut blobs,
        b"/proj/build/opts.inc",
        vec![
            GeneratedFact {
                opens_root: false,
                included_in_root: true,
                mentions_root_qualifier: false,
                referenced_keys: vec![],
            }
            .into_row(),
        ],
    );

    let shards = VecShards {
        items: vec![(
            d(100),
            "/proj/src/flags.cpp".to_owned(),
            Some(make_shard(
                d(100),
                Facts { rule: rule(), pp_complete: true, blobs: vec![b_owned, b_gen] },
                vec![
                    Counter { name: "m4.s0.fact_bytes".to_owned(), value: 512 },
                    Counter { name: "m4.s0.directive_table_passes".to_owned(), value: 1 },
                ],
            )),
        )],
    };

    let census = collect_census(&shards, Some(b"/proj")).unwrap();
    assert!(census.is_clean());
    assert_eq!(census.max_directive_table_passes, 1);
    assert_eq!(census.total_survey_fact_bytes, 512);
    let census_json_str = census.render_json(&d(9), "0.0.0", "1.3.0").unwrap();
    let census_val = json::parse(census_json_str.as_bytes()).unwrap();
    assert_eq!(census_val.get("format").and_then(|v| v.as_str()), Some(CENSUS_JSON_FORMAT));

    let mut files = BTreeMap::new();
    files.insert(b"/proj/src/flags.h".to_vec(), vec![b' '; 256]);
    let handle = SurveyHandle::new();
    let mut opts = FoldOptions::new(rule(), no_owned(), Wraps::Wired, Derived::Unwired);
    opts.policy = Policy::parse("stay legacy::pinned()\n").unwrap();
    opts.rules.push(Box::new(SurveyCollector::new(handle.clone())));
    let out = fold(&shards, &blobs, &files, &mut opts).unwrap();
    let snap = handle.take().unwrap();
    let report =
        build_report(&out, &snap, census, &[b"/proj/src/orphan.h".to_vec()], Some(b"/proj"));

    // Check sections.
    assert_eq!(report.generated.len(), 1);
    assert_eq!(report.generated[0].kind, GeneratedKind::Fragment);
    assert_eq!(report.macro_audit.owned.len(), 1);
    assert_eq!(report.macro_audit.owned[0].vote, MacroVoteStatus::Agree);
    assert_eq!(report.macro_audit.crossing.len(), 1);
    assert_eq!(report.operator_bridges.enums.len(), 1);
    assert_eq!(report.operator_bridges.enums[0].enum_name, "legacy::Flags");
    assert!(!report.operator_bridges.enums[0].held_by_adl);
    assert_eq!(report.uncovered.unread_owned_files, vec!["src/orphan.h"]);

    // Verify fixed heading order in text output.
    let text = report.render_text();
    let headings = [
        "## 1. closure",
        "## 2. stay set",
        "## 3. declared, never defined",
        "## 4. collisions",
        "## 5. macro audit",
        "## 6. generated",
        "## 7. uncovered",
        "## 8. strings, RTTI, symbols",
        "## 9. operator bridges",
        "## 10. ADL watch list",
        "## 11. census",
        "## 12. estimate",
    ];
    let mut last_pos = 0usize;
    for h in headings {
        let pos = text.find(h).unwrap_or_else(|| panic!("missing heading `{h}` in:\n{text}"));
        assert!(pos >= last_pos, "heading `{h}` out of order");
        last_pos = pos;
    }
    assert!(text.contains("pending M4-R2"), "{text}");
    assert!(text.contains("pending M4-R1b"), "{text}");
    assert!(text.contains("pending WP-196"), "{text}");
    // SF4: text report §11 carries m4.s0.* totals matching JSON.
    assert!(text.contains("m4.s0.fact_bytes: total=512 max=512"), "{text}");
    assert!(text.contains("m4.s0.directive_table_passes: max=1"), "{text}");
    // SF5: macro vote is explicitly labeled estimated.
    assert!(text.contains("estimated_vote agree"), "{text}");

    // Verify JSON format parses cleanly and carries all 12 sections.
    let json_text = report.render_json().unwrap();
    let val = json::parse(json_text.as_bytes()).unwrap();
    assert_eq!(val.get("format").and_then(|v| v.as_str()), Some(SURVEY_JSON_FORMAT));
    // SF4: JSON stay_set carries s4_list and s5_list matching text.
    let stay_json = val.get("stay_set").unwrap();
    assert_eq!(stay_json.get("s4_list").and_then(|v| v.as_str()), Some("pending M4-R2"));
    assert_eq!(stay_json.get("s5_list").and_then(|v| v.as_str()), Some("pending WP-196"));
    // SF5: JSON macro_audit.owned uses estimated_vote.
    let owned_macros_json =
        val.get("macro_audit").unwrap().get("owned").unwrap().as_array().unwrap();
    assert_eq!(owned_macros_json[0].get("estimated_vote").and_then(|v| v.as_str()), Some("agree"));
    for key in [
        "closure",
        "stay_set",
        "declared_never_defined",
        "collisions",
        "macro_audit",
        "generated",
        "uncovered",
        "strings_rtti_symbols",
        "operator_bridges",
        "adl_watch_list",
        "census",
        "estimate",
    ] {
        assert!(val.get(key).is_some(), "JSON missing section `{key}`:\n{json_text}");
    }
}

#[test]
fn own_g_survey_s1g_and_unlisted_root_files_text_and_json() {
    let (k_s1g, k_unlisted) = (d(11), d(12));
    let mut store = BTreeMap::new();
    let b_gen = put_blob(
        &mut store,
        b"/proj/build/abi-breaking.h",
        vec![
            OwnershipFact {
                entities: vec![OwnershipEntry {
                    key: k_s1g,
                    kind: KeyKind::Variable,
                    dependency: false,
                    rebuilt_opening: true,
                    is_unit: true,
                    unit: None,
                    designator: None,
                    designator_known: true,
                    name: "legacy::DisableABIBreakingChecks".to_owned(),
                    namespace_path: vec![b"legacy".to_vec()],
                }],
                local: Vec::new(),
            }
            .into_row(),
            GeneratedFact {
                opens_root: true,
                included_in_root: false,
                mentions_root_qualifier: false,
                referenced_keys: Vec::new(),
            }
            .into_row(),
        ],
    );
    let b_unlisted = put_blob(
        &mut store,
        b"/proj/extra/unlisted.h",
        vec![
            OwnershipFact {
                entities: vec![OwnershipEntry {
                    key: k_unlisted,
                    kind: KeyKind::Function,
                    dependency: true,
                    rebuilt_opening: false,
                    is_unit: true,
                    unit: None,
                    designator: None,
                    designator_known: true,
                    name: "legacy::unlisted_fn()".to_owned(),
                    namespace_path: vec![b"legacy".to_vec()],
                }],
                local: Vec::new(),
            }
            .into_row(),
        ],
    );
    let shard = make_shard(
        d(0x99),
        Facts { rule: rule(), pp_complete: true, blobs: vec![b_gen, b_unlisted] },
        vec![],
    );
    let shards = VecShards { items: vec![(d(0x99), "/proj/src/a.cpp".to_owned(), Some(shard))] };
    let ownership = slip_model::transform::Ownership {
        owned: vec![b"/proj/src".to_vec()],
        readonly: Vec::new(),
        rebuilt: vec![b"/proj/build".to_vec()],
    };
    let handle = SurveyHandle::new();
    let mut opts = FoldOptions::new(rule(), ownership, Wraps::Unwired, Derived::Unwired);
    opts.unlisted_readonly = true;
    opts.rules.push(Box::new(SurveyCollector::new(handle.clone())));
    let out = fold(&shards, &store, &NoFiles, &mut opts).unwrap();
    let snap = handle.take().unwrap();
    let census = collect_census(&shards, Some(b"/proj")).unwrap();
    let report = build_report(&out, &snap, census, &[], Some(b"/proj"));

    assert_eq!(report.stay_set.s1_count, 1);
    assert_eq!(report.stay_set.s1g_count, 1);
    assert_eq!(report.stay_set.s1g_list, vec!["legacy::DisableABIBreakingChecks"]);
    assert_eq!(report.generated_held, vec!["legacy::DisableABIBreakingChecks"]);
    assert_eq!(report.unlisted_root_files, vec!["extra/unlisted.h"]);

    let text = report.render_text();
    assert!(text.contains("S1g generated: 1"), "{text}");
    assert!(text.contains("held until derived edits (S1g): 1"), "{text}");
    assert!(text.contains("legacy::DisableABIBreakingChecks"), "{text}");
    assert!(text.contains("unlisted files declaring under legacy: 1"), "{text}");
    assert!(text.contains("extra/unlisted.h"), "{text}");

    let json_text = report.render_json().unwrap();
    let val = json::parse(json_text.as_bytes()).unwrap();
    assert_eq!(
        val.get("stay_set").and_then(|s| s.get("s1g_generated")).and_then(json::Value::as_u64),
        Some(1)
    );
    let gh = val.get("generated_held").and_then(json::Value::as_array).unwrap();
    assert_eq!(gh.len(), 1);
    assert_eq!(gh[0].as_str(), Some("legacy::DisableABIBreakingChecks"));
    let ul = val.get("unlisted_root_files").and_then(json::Value::as_array).unwrap();
    assert_eq!(ul.len(), 1);
    assert_eq!(ul[0].as_str(), Some("extra/unlisted.h"));
}
