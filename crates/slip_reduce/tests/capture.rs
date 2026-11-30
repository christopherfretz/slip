//! WP-196 (M4-R1b): fold-level tests for `capture(F)`, `opcapture(F)`,
//! `opcapture_all(F)`, S5 collision detection & S7 fixed-point convergence,
//! observer-order independence, consulted remapping, and survey report S5 /
//! collisions / ADL watch list (`docs/wp/WP-196.md`,
//! `docs/design/09-namespace-migration.md` §3.3, §4, §6.2 R5/R6b/R10/R11,
//! §11.1, §14.3, §17.4).

use std::collections::BTreeMap;

use slip_model::digests::Digests;
use slip_model::hash::content_digest;
use slip_model::keys::KeyKind;
use slip_model::migrate::{
    BASIS_KIND_CAPTURE, BASIS_KIND_OPCAPTURE, BASIS_KIND_OPCAPTURE_ALL, CAPTURE_FLAG_FROM_ARRIVAL,
    CAPTURE_FLAG_HAS_NAMESPACE, CAPTURE_FLAG_HAS_NON_FUNCTION, CAPTURE_FLAG_MERGE_ONLY,
    CapturePart, Consulted, DefinedFact, DestChainWrite, DestClosureEdge, DestDecl, DestDeclKind,
    FactBlob, FactRow, Facts, FileBasisPart, MemberUnit, MembersFact, MigrateRule, NamesFact,
    NamespaceOpening, OpCaptureAllPart, OpCapturePart, OwnershipEntry, OwnershipFact, Policy,
    PrimariesFact, PrimaryLink, RootEntitiesFact, RootEntityEntry, S5DeclsFact, S5DestName,
    S5MoverDecl, ShadowEntry, ShadowScopeKind, ShadowsFact, StayReason, StaySetPart, WrittenIdent,
    consult_file_ext_key,
};
use slip_model::{Digest, Outcome, Phase, Shard, Status};
use slip_reduce::Shards;
use slip_reduce::capture::CaptureAndS5Rule;
use slip_reduce::fold::{FoldOptions, NoFiles, fold, observers_to_remap};
use slip_reduce::survey::{SurveyCollector, SurveyHandle, build_report, collect_census};

fn d(n: u8) -> Digest {
    Digest([n; 32])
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

fn make_shard(observer: Digest, mut blobs: Vec<Digest>) -> Vec<u8> {
    blobs.sort();
    blobs.dedup();
    Shard {
        observer,
        phase: Phase::Map,
        round: 0,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: None,
        counters: vec![],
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
        facts: Some(Facts { rule: rule(), pp_complete: true, blobs }),
        consulted: None,
        relaxed: None,
        owned_lists: None,
        ownership_pending: None,
        pins: None,
        cmdline_skipped: None,
    }
    .to_bytes()
}

fn put_blob(blobs: &mut BTreeMap<Digest, Vec<u8>>, file: &[u8], mut rows: Vec<FactRow>) -> Digest {
    rows.sort_by_key(|r| r.kind);
    let blob = FactBlob::new(file.to_vec(), rows);
    let bytes = blob.to_bytes();
    let id = content_digest(&bytes);
    blobs.insert(id, bytes);
    id
}

fn load_file_part(folded: &slip_reduce::fold::FoldOutput, file: &[u8]) -> Option<FileBasisPart> {
    let dig = folded.basis.file_part(file)?;
    let bytes = folded.parts_bytes.get(&dig)?;
    Some(FileBasisPart::from_bytes(bytes).unwrap())
}

fn load_capture(folded: &slip_reduce::fold::FoldOutput, file: &[u8]) -> Option<CapturePart> {
    let part = load_file_part(folded, file)?;
    let raw = part.extension(BASIS_KIND_CAPTURE)?;
    Some(CapturePart::from_bytes(raw).unwrap())
}

fn load_opcapture(folded: &slip_reduce::fold::FoldOutput, file: &[u8]) -> Option<OpCapturePart> {
    let part = load_file_part(folded, file)?;
    let raw = part.extension(BASIS_KIND_OPCAPTURE)?;
    Some(OpCapturePart::from_bytes(raw).unwrap())
}

fn load_opcapture_all(
    folded: &slip_reduce::fold::FoldOutput,
    file: &[u8],
) -> Option<OpCaptureAllPart> {
    let part = load_file_part(folded, file)?;
    let raw = part.extension(BASIS_KIND_OPCAPTURE_ALL)?;
    Some(OpCaptureAllPart::from_bytes(raw).unwrap())
}

fn stay_set(folded: &slip_reduce::fold::FoldOutput) -> StaySetPart {
    StaySetPart::from_bytes(&folded.parts_bytes[&folded.basis.stay_set]).unwrap()
}

fn own_entry(unit: Digest, kind: KeyKind, name: &str, ns: Vec<Vec<u8>>) -> OwnershipEntry {
    OwnershipEntry {
        key: unit,
        kind,
        dependency: false,
        is_unit: true,
        unit: None,
        name: name.to_owned(),
        namespace_path: ns,
    }
}

fn basic_ownership(unit: Digest, kind: KeyKind, name: &str, ns: Vec<Vec<u8>>) -> FactRow {
    OwnershipFact { entities: vec![own_entry(unit, kind, name, ns)], local: vec![] }.into_row()
}

fn basic_defined(units: Vec<Digest>) -> FactRow {
    let mut defined = units;
    defined.sort();
    defined.dedup();
    DefinedFact { defined, declared_only: vec![], declared_only_members: vec![] }.into_row()
}

fn basic_members_many(units: &[Digest], ns_path: Vec<Vec<u8>>) -> FactRow {
    let members: Vec<MemberUnit> = units
        .iter()
        .enumerate()
        .map(|(i, &key)| MemberUnit { lo: 20 + i as u64 * 20, hi: 38 + i as u64 * 20, key })
        .collect();
    let body_hi = 20 + units.len() as u64 * 20;
    MembersFact {
        outside: vec![],
        openings: vec![NamespaceOpening {
            namespace_path: ns_path,
            is_inline: false,
            open_offset: 0,
            body_lo: 18,
            body_hi,
            close_offset: body_hi + 1,
            members,
            barriers: vec![],
            has_skipped_group: false,
            in_included_root: false,
            owned_macro: false,
            unkeyed: vec![],
        }],
    }
    .into_row()
}

fn basic_members(unit: Digest, ns_path: Vec<Vec<u8>>) -> FactRow {
    basic_members_many(&[unit], ns_path)
}

// ---------------------------------------------------------------------------
// Required WP-196 fold test 1: `opcapture-greedy-template`
// ---------------------------------------------------------------------------

#[test]
fn opcapture_greedy_template() {
    let mut blobs = BTreeMap::new();
    let k_mover = d(10);
    let k_greedy_op = d(20);
    let k_nongreedy_op = d(21);
    let k_greedy_fn = d(22);

    // Header `h.h` contains a moving function in `legacy` (new chain = `acme`)
    // and writes `operator+`, `operator==`, and `plain_fn`.
    let b_h = put_blob(
        &mut blobs,
        b"/proj/h.h",
        vec![
            basic_ownership(
                k_mover,
                KeyKind::Function,
                "legacy::use_it()",
                vec![b"legacy".to_vec()],
            ),
            basic_defined(vec![k_mover]),
            basic_members(k_mover, vec![b"legacy".to_vec()]),
            NamesFact {
                written: vec![
                    WrittenIdent {
                        ident: b"operator+".to_vec(),
                        contexts: vec![vec![b"legacy".to_vec()]],
                    },
                    WrittenIdent {
                        ident: b"operator==".to_vec(),
                        contexts: vec![vec![b"legacy".to_vec()]],
                    },
                    WrittenIdent {
                        ident: b"plain_fn".to_vec(),
                        contexts: vec![vec![b"legacy".to_vec()]],
                    },
                ],
                dest_decls: vec![],
                dest_closures: vec![],
            }
            .into_row(),
        ],
    );

    // Destination header `acme.h` declares:
    // - non-greedy function `operator+` in `acme` -> in NEITHER `opcapture`, `opcapture_all`, NOR `capture`
    // - greedy template `operator==` in `acme` -> in `opcapture` & `opcapture_all`, NEVER in `capture`
    // - greedy template `plain_fn` in `acme` -> in `capture`, `opcapture`, AND `opcapture_all`
    let b_acme = put_blob(
        &mut blobs,
        b"/proj/acme.h",
        vec![
            NamesFact {
                written: vec![],
                dest_decls: vec![
                    DestDecl {
                        ns_path: vec![b"acme".to_vec()],
                        ident: b"operator+".to_vec(),
                        kind: DestDeclKind::Function(k_nongreedy_op),
                        is_inline: false,
                    },
                    DestDecl {
                        ns_path: vec![b"acme".to_vec()],
                        ident: b"operator==".to_vec(),
                        kind: DestDeclKind::GreedyTemplate(k_greedy_op),
                        is_inline: false,
                    },
                    DestDecl {
                        ns_path: vec![b"acme".to_vec()],
                        ident: b"plain_fn".to_vec(),
                        kind: DestDeclKind::GreedyTemplate(k_greedy_fn),
                        is_inline: false,
                    },
                ],
                dest_closures: vec![],
            }
            .into_row(),
        ],
    );

    let shards = VecShards {
        items: vec![(d(1), "/proj/a.cpp".to_owned(), Some(make_shard(d(1), vec![b_h, b_acme])))],
    };

    let mut opts = FoldOptions::new(rule());
    opts.rules.push(Box::new(CaptureAndS5Rule::new()));
    let folded = fold(&shards, &blobs, &NoFiles, &mut opts).unwrap();

    // `capture(/proj/h.h)`: contains `plain_fn`, NEVER any operator name!
    let cap = load_capture(&folded, b"/proj/h.h").expect("capture part");
    assert!(cap.entry(b"plain_fn").is_some());
    assert!(cap.entry(b"operator==").is_none(), "operator names must NEVER enter capture(F)");
    assert!(cap.entry(b"operator+").is_none(), "operator names must NEVER enter capture(F)");

    // `opcapture(/proj/h.h)`: contains greedy `operator==` and `plain_fn`, NOT non-greedy `operator+`!
    let opcap = load_opcapture(&folded, b"/proj/h.h").expect("opcapture part");
    assert!(opcap.entry(b"operator==").is_some());
    assert!(opcap.entry(b"plain_fn").is_some());
    assert!(opcap.entry(b"operator+").is_none());

    // `opcapture_all(/proj/h.h)`: contains greedy `operator==` and `plain_fn`, NOT non-greedy `operator+`!
    let opcap_all = load_opcapture_all(&folded, b"/proj/h.h").expect("opcapture_all part");
    assert!(opcap_all.contains(b"operator=="));
    assert!(opcap_all.contains(b"plain_fn"));
    assert!(!opcap_all.contains(b"operator+"));
}

// ---------------------------------------------------------------------------
// Required WP-196 fold test 2: `opcapture-all-any-destination-namespace`
// ---------------------------------------------------------------------------

#[test]
fn opcapture_all_any_destination_namespace() {
    let mut blobs = BTreeMap::new();
    let k_mover_ty = d(30);
    let k_greedy_assoc = d(31);
    let k_greedy_unrelated = d(32);

    // File `u.cpp` has a moving entity in `legacy::assoc` (so post-image associated
    // namespace is `acme::assoc`). In the same observer, `acme::assoc` declares
    // greedy `operator<<` AND an UNRELATED destination namespace `acme::other_sub`
    // declares greedy `operator>>`.
    let b_u = put_blob(
        &mut blobs,
        b"/proj/u.cpp",
        vec![
            basic_ownership(
                k_mover_ty,
                KeyKind::Class,
                "legacy::assoc::Tag",
                vec![b"legacy".to_vec(), b"assoc".to_vec()],
            ),
            basic_defined(vec![k_mover_ty]),
            basic_members(k_mover_ty, vec![b"legacy".to_vec(), b"assoc".to_vec()]),
            RootEntitiesFact {
                entities: vec![RootEntityEntry {
                    key: k_mover_ty,
                    unit: k_mover_ty,
                    kind: KeyKind::Class,
                    ident: b"Tag".to_vec(),
                    name: "legacy::assoc::Tag".to_owned(),
                    namespace_path: vec![b"legacy".to_vec(), b"assoc".to_vec()],
                    is_hidden_friend: false,
                    is_defined: true,
                }],
                dest_chain_writes: vec![],
            }
            .into_row(),
            NamesFact {
                written: vec![],
                dest_decls: vec![
                    DestDecl {
                        ns_path: vec![b"acme".to_vec(), b"assoc".to_vec()],
                        ident: b"operator<<".to_vec(),
                        kind: DestDeclKind::GreedyTemplate(k_greedy_assoc),
                        is_inline: false,
                    },
                    DestDecl {
                        ns_path: vec![b"acme".to_vec(), b"other_sub".to_vec()],
                        ident: b"operator>>".to_vec(),
                        kind: DestDeclKind::GreedyTemplate(k_greedy_unrelated),
                        is_inline: false,
                    },
                ],
                dest_closures: vec![],
            }
            .into_row(),
        ],
    );

    let shards = VecShards {
        items: vec![(d(2), "/proj/u.cpp".to_owned(), Some(make_shard(d(2), vec![b_u])))],
    };

    let mut opts = FoldOptions::new(rule());
    opts.rules.push(Box::new(CaptureAndS5Rule::new()));
    let folded = fold(&shards, &blobs, &NoFiles, &mut opts).unwrap();

    // `opcapture`: contains `operator<<` (associated namespace `acme::assoc`),
    // MUST NOT contain `operator>>` (unrelated `acme::other_sub`)!
    let opcap = load_opcapture(&folded, b"/proj/u.cpp").expect("opcapture part");
    assert!(opcap.entry(b"operator<<").is_some());
    assert!(
        opcap.entry(b"operator>>").is_none(),
        "opcapture must NOT include unrelated destination namespace acme::other_sub"
    );

    // `opcapture_all`: contains BOTH `operator<<` AND `operator>>` (ANY destination namespace)!
    let opcap_all = load_opcapture_all(&folded, b"/proj/u.cpp").expect("opcapture_all part");
    assert!(opcap_all.contains(b"operator<<"));
    assert!(
        opcap_all.contains(b"operator>>"),
        "opcapture_all MUST include greedy template in ANY destination namespace"
    );
}

// ---------------------------------------------------------------------------
// Required WP-196 fold test 3: `capture-merge-only-row`
// ---------------------------------------------------------------------------

#[test]
fn capture_merge_only_row() {
    let mut blobs = BTreeMap::new();
    let k_mover = d(40);

    // File `f.h` writes `detail`, `mixed`, and `via_dir` inside moving `legacy`.
    // Destination `acme` declares:
    // - `namespace detail {}` (direct non-inline namespace ONLY) -> MERGE_ONLY!
    // - `namespace mixed {}` AND `struct mixed {};` -> NOT merge-only!
    // - `using namespace ext;` where `ext` declares `namespace via_dir {}` -> NOT merge-only!
    let b_f = put_blob(
        &mut blobs,
        b"/proj/f.h",
        vec![
            basic_ownership(
                k_mover,
                KeyKind::Function,
                "legacy::use_all()",
                vec![b"legacy".to_vec()],
            ),
            basic_defined(vec![k_mover]),
            basic_members(k_mover, vec![b"legacy".to_vec()]),
            NamesFact {
                written: vec![
                    WrittenIdent {
                        ident: b"detail".to_vec(),
                        contexts: vec![vec![b"legacy".to_vec()]],
                    },
                    WrittenIdent {
                        ident: b"mixed".to_vec(),
                        contexts: vec![vec![b"legacy".to_vec()]],
                    },
                    WrittenIdent {
                        ident: b"via_dir".to_vec(),
                        contexts: vec![vec![b"legacy".to_vec()]],
                    },
                ],
                dest_decls: vec![],
                dest_closures: vec![],
            }
            .into_row(),
        ],
    );

    let b_dest = put_blob(
        &mut blobs,
        b"/proj/dest.h",
        vec![
            NamesFact {
                written: vec![],
                dest_decls: vec![
                    DestDecl {
                        ns_path: vec![b"acme".to_vec()],
                        ident: b"detail".to_vec(),
                        kind: DestDeclKind::Namespace,
                        is_inline: false,
                    },
                    DestDecl {
                        ns_path: vec![b"acme".to_vec()],
                        ident: b"mixed".to_vec(),
                        kind: DestDeclKind::Namespace,
                        is_inline: false,
                    },
                    DestDecl {
                        ns_path: vec![b"acme".to_vec()],
                        ident: b"mixed".to_vec(),
                        kind: DestDeclKind::Other,
                        is_inline: false,
                    },
                    DestDecl {
                        ns_path: vec![b"ext".to_vec()],
                        ident: b"via_dir".to_vec(),
                        kind: DestDeclKind::Namespace,
                        is_inline: false,
                    },
                ],
                dest_closures: vec![DestClosureEdge {
                    from_ns: vec![b"acme".to_vec()],
                    to_ns: vec![b"ext".to_vec()],
                }],
            }
            .into_row(),
        ],
    );

    let shards = VecShards {
        items: vec![(d(3), "/proj/a.cpp".to_owned(), Some(make_shard(d(3), vec![b_f, b_dest])))],
    };

    let mut opts = FoldOptions::new(rule());
    opts.rules.push(Box::new(CaptureAndS5Rule::new()));
    let folded = fold(&shards, &blobs, &NoFiles, &mut opts).unwrap();

    let cap = load_capture(&folded, b"/proj/f.h").expect("capture part");
    let e_detail = cap.entry(b"detail").expect("detail entry");
    assert!(e_detail.is_merge_only(), "direct non-inline namespace only -> merge-only");
    assert_eq!(e_detail.flags & CAPTURE_FLAG_MERGE_ONLY, CAPTURE_FLAG_MERGE_ONLY);
    assert_eq!(e_detail.flags & CAPTURE_FLAG_HAS_NAMESPACE, CAPTURE_FLAG_HAS_NAMESPACE);
    assert_eq!(e_detail.flags & CAPTURE_FLAG_HAS_NON_FUNCTION, 0);

    let e_mixed = cap.entry(b"mixed").expect("mixed entry");
    assert!(!e_mixed.is_merge_only(), "namespace + struct -> NOT merge-only");
    assert_ne!(e_mixed.flags & CAPTURE_FLAG_HAS_NON_FUNCTION, 0);

    let e_via = cap.entry(b"via_dir").expect("via_dir entry");
    assert!(!e_via.is_merge_only(), "namespace via directive closure -> NOT merge-only");
    assert_eq!(e_via.flags & CAPTURE_FLAG_MERGE_ONLY, 0);
}

// ---------------------------------------------------------------------------
// Required WP-196 fold test 4: `s5-fixed-point-with-s7`
// ---------------------------------------------------------------------------

#[test]
#[allow(clippy::too_many_lines)]
fn s5_fixed_point_with_s7() {
    let mut blobs = BTreeMap::new();
    let k_primary = d(50);
    let k_explicit_spec = d(51);
    let k_partial_spec = d(52);
    let k_sibling = d(53);

    // `legacy::Box<T>` collides by name with `acme::Box` (S5).
    // `legacy::Box<int>` (explicit spec) and `legacy::Box<T*>` (partial spec)
    // are linked via `PrimariesFact` (S7) and MUST stay in the SAME fold
    // fixed-point! `legacy::KeepMoving` has no collision and MUST move.
    // Policy `moves legacy::Box` MUST NOT override S5 (`09` §4, §10)!
    let b_a = put_blob(
        &mut blobs,
        b"/proj/a.cpp",
        vec![
            OwnershipFact {
                entities: vec![
                    own_entry(
                        k_primary,
                        KeyKind::ClassTemplate,
                        "legacy::Box",
                        vec![b"legacy".to_vec()],
                    ),
                    own_entry(
                        k_explicit_spec,
                        KeyKind::Class,
                        "legacy::Box<int>",
                        vec![b"legacy".to_vec()],
                    ),
                    own_entry(
                        k_partial_spec,
                        KeyKind::ClassTemplate,
                        "legacy::Box<T*>",
                        vec![b"legacy".to_vec()],
                    ),
                    own_entry(
                        k_sibling,
                        KeyKind::Class,
                        "legacy::KeepMoving",
                        vec![b"legacy".to_vec()],
                    ),
                ],
                local: vec![],
            }
            .into_row(),
            basic_defined(vec![k_primary, k_explicit_spec, k_partial_spec, k_sibling]),
            basic_members_many(
                &[k_primary, k_explicit_spec, k_partial_spec, k_sibling],
                vec![b"legacy".to_vec()],
            ),
            PrimariesFact {
                links: vec![
                    PrimaryLink { dependent: k_explicit_spec, primary: k_primary },
                    PrimaryLink { dependent: k_partial_spec, primary: k_primary },
                ],
            }
            .into_row(),
            S5DeclsFact {
                movers: vec![
                    S5MoverDecl {
                        key: k_primary,
                        unit: k_primary,
                        ident: b"Box".to_vec(),
                        name: "legacy::Box".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                        is_hidden_friend: false,
                        func_relocated_key: None,
                    },
                    S5MoverDecl {
                        key: k_sibling,
                        unit: k_sibling,
                        ident: b"KeepMoving".to_vec(),
                        name: "legacy::KeepMoving".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                        is_hidden_friend: false,
                        func_relocated_key: None,
                    },
                ],
                dest_names: vec![S5DestName {
                    ns_path: vec![b"acme".to_vec()],
                    ident: b"Box".to_vec(),
                    func_key: None,
                    name: "acme::Box".to_owned(),
                }],
            }
            .into_row(),
            NamesFact {
                written: vec![],
                dest_decls: vec![DestDecl {
                    ns_path: vec![b"acme".to_vec()],
                    ident: b"Box".to_vec(),
                    kind: DestDeclKind::Other,
                    is_inline: false,
                }],
                dest_closures: vec![],
            }
            .into_row(),
        ],
    );

    let shards = VecShards {
        items: vec![(d(4), "/proj/a.cpp".to_owned(), Some(make_shard(d(4), vec![b_a])))],
    };

    let files = BTreeMap::from([(b"/proj/a.cpp".to_vec(), vec![b' '; 200])]);
    let mut opts = FoldOptions::new(rule());
    opts.policy = Policy::parse("moves legacy::Box").unwrap();
    opts.rules.push(Box::new(CaptureAndS5Rule::new()));
    let folded = fold(&shards, &blobs, &files, &mut opts).unwrap();

    let stay = stay_set(&folded);
    assert_eq!(stay.get(&k_primary), Some(&[StayReason::S5Collision][..]));
    assert_eq!(stay.get(&k_explicit_spec), Some(&[StayReason::S7Primary][..]));
    assert_eq!(stay.get(&k_partial_spec), Some(&[StayReason::S7Primary][..]));
    assert_eq!(stay.get(&k_sibling), None, "non-colliding sibling must move");
}

// ---------------------------------------------------------------------------
// Observer-order independence & observer-scoping (never unrelated observer!)
// ---------------------------------------------------------------------------

#[test]
#[allow(clippy::too_many_lines)]
fn capture_observer_order_independent_and_observer_scoped() {
    let mut blobs = BTreeMap::new();
    let k_mover = d(60);

    // `shared.h` writes `only_in_obs3` and `seen_by_obs1` inside `legacy`.
    let b_shared = put_blob(
        &mut blobs,
        b"/proj/shared.h",
        vec![
            basic_ownership(
                k_mover,
                KeyKind::Function,
                "legacy::fn_in_shared()",
                vec![b"legacy".to_vec()],
            ),
            basic_defined(vec![k_mover]),
            basic_members(k_mover, vec![b"legacy".to_vec()]),
            NamesFact {
                written: vec![
                    WrittenIdent {
                        ident: b"only_in_obs3".to_vec(),
                        contexts: vec![vec![b"legacy".to_vec()]],
                    },
                    WrittenIdent {
                        ident: b"seen_by_obs1".to_vec(),
                        contexts: vec![vec![b"legacy".to_vec()]],
                    },
                ],
                dest_decls: vec![],
                dest_closures: vec![],
            }
            .into_row(),
        ],
    );

    // Observer 1 reads `shared.h` AND `obs1_acme.h` (declares `acme::seen_by_obs1`).
    let b_obs1_acme = put_blob(
        &mut blobs,
        b"/proj/obs1_acme.h",
        vec![
            NamesFact {
                written: vec![],
                dest_decls: vec![DestDecl {
                    ns_path: vec![b"acme".to_vec()],
                    ident: b"seen_by_obs1".to_vec(),
                    kind: DestDeclKind::Other,
                    is_inline: false,
                }],
                dest_closures: vec![],
            }
            .into_row(),
        ],
    );

    // Observer 2 reads `shared.h` alone.
    // Observer 3 does NOT read `shared.h` — it reads `obs3_acme.h` declaring
    // `acme::only_in_obs3` and greedy template `operator%`.
    let b_obs3_acme = put_blob(
        &mut blobs,
        b"/proj/obs3_acme.h",
        vec![
            NamesFact {
                written: vec![],
                dest_decls: vec![
                    DestDecl {
                        ns_path: vec![b"acme".to_vec()],
                        ident: b"only_in_obs3".to_vec(),
                        kind: DestDeclKind::Other,
                        is_inline: false,
                    },
                    DestDecl {
                        ns_path: vec![b"acme".to_vec()],
                        ident: b"operator%".to_vec(),
                        kind: DestDeclKind::GreedyTemplate(d(61)),
                        is_inline: false,
                    },
                ],
                dest_closures: vec![],
            }
            .into_row(),
        ],
    );

    let s1 =
        (d(1), "/proj/tu1.cpp".to_owned(), Some(make_shard(d(1), vec![b_shared, b_obs1_acme])));
    let s2 = (d(2), "/proj/tu2.cpp".to_owned(), Some(make_shard(d(2), vec![b_shared])));
    let s3 = (d(3), "/proj/tu3.cpp".to_owned(), Some(make_shard(d(3), vec![b_obs3_acme])));

    let mut opts_fwd = FoldOptions::new(rule());
    opts_fwd.rules.push(Box::new(CaptureAndS5Rule::new()));
    let fwd = fold(
        &VecShards { items: vec![s1.clone(), s2.clone(), s3.clone()] },
        &blobs,
        &NoFiles,
        &mut opts_fwd,
    )
    .unwrap();

    let mut opts_rev = FoldOptions::new(rule());
    opts_rev.rules.push(Box::new(CaptureAndS5Rule::new()));
    let rev =
        fold(&VecShards { items: vec![s3, s2, s1] }, &blobs, &NoFiles, &mut opts_rev).unwrap();

    assert_eq!(fwd.root_digest, rev.root_digest, "basis root digest must be order-independent");

    let cap = load_capture(&fwd, b"/proj/shared.h").expect("capture for shared.h");
    assert!(cap.entry(b"seen_by_obs1").is_some(), "observer 1 reads shared.h");
    assert!(
        cap.entry(b"only_in_obs3").is_none(),
        "observer 3 does NOT read shared.h -> must NOT pollute capture(shared.h)"
    );
    assert!(
        load_opcapture_all(&fwd, b"/proj/shared.h").is_none(),
        "observer 3's greedy template must NOT pollute opcapture_all(shared.h)"
    );
}

// ---------------------------------------------------------------------------
// Consulted remapping when a pin removes an R11 arrival from `capture(F)`
// ---------------------------------------------------------------------------

#[test]
fn capture_consulted_remaps_observer_when_pin_removes_arrival() {
    let mut blobs = BTreeMap::new();
    let k_arriving = d(70);

    // `user.h` writes `helper` in a non-moving `acme` context (`dest_chain_writes`).
    // `legacy.h` defines `legacy::helper()`, which arrives into `acme`.
    let b_user = put_blob(
        &mut blobs,
        b"/proj/user.h",
        vec![
            RootEntitiesFact {
                entities: vec![],
                dest_chain_writes: vec![DestChainWrite {
                    ident: b"helper".to_vec(),
                    is_readonly: false,
                    is_adl_call: false,
                }],
            }
            .into_row(),
        ],
    );
    let b_legacy = put_blob(
        &mut blobs,
        b"/proj/legacy.h",
        vec![
            basic_ownership(
                k_arriving,
                KeyKind::Function,
                "legacy::helper()",
                vec![b"legacy".to_vec()],
            ),
            basic_defined(vec![k_arriving]),
            basic_members(k_arriving, vec![b"legacy".to_vec()]),
            S5DeclsFact {
                movers: vec![S5MoverDecl {
                    key: k_arriving,
                    unit: k_arriving,
                    ident: b"helper".to_vec(),
                    name: "legacy::helper()".to_owned(),
                    namespace_path: vec![b"legacy".to_vec()],
                    is_hidden_friend: false,
                    func_relocated_key: Some(d(71)),
                }],
                dest_names: vec![],
            }
            .into_row(),
        ],
    );

    let shards = VecShards {
        items: vec![(
            d(5),
            "/proj/a.cpp".to_owned(),
            Some(make_shard(d(5), vec![b_user, b_legacy])),
        )],
    };

    // Round 0: `legacy::helper()` moves -> arrives in `acme` -> `capture(user.h)` has `helper`.
    let mut opts0 = FoldOptions::new(rule());
    opts0.rules.push(Box::new(CaptureAndS5Rule::new()));
    let b0 = fold(&shards, &blobs, &NoFiles, &mut opts0).unwrap();
    let cap0 = load_capture(&b0, b"/proj/user.h").expect("arrival present in round 0");
    let e0 = cap0.entry(b"helper").expect("helper entry");
    assert_eq!(e0.flags & CAPTURE_FLAG_FROM_ARRIVAL, CAPTURE_FLAG_FROM_ARRIVAL);
    assert!(e0.is_arrival_only());
    assert_eq!(cap0.arrival(b"helper").unwrap().movers[0].unit, k_arriving);

    // Round 1: pin `legacy::helper()` -> stays -> arrival disappears!
    let mut opts1 = FoldOptions::new(rule());
    opts1.pins = vec![k_arriving];
    opts1.rules.push(Box::new(CaptureAndS5Rule::new()));
    let b1 = fold(&shards, &blobs, &NoFiles, &mut opts1).unwrap();
    assert!(
        load_capture(&b1, b"/proj/user.h").is_none(),
        "pinning the arriving mover removes the arrival from capture(user.h)"
    );

    // An observer that consulted ONLY `consult_file_ext_key("/proj/user.h", BASIS_KIND_CAPTURE)`
    // MUST be scheduled for remapping between b0 and b1!
    let consulted = Consulted {
        basis: b0.root_digest,
        keys: vec![consult_file_ext_key(b"/proj/user.h", BASIS_KIND_CAPTURE)],
    };
    let to_remap = observers_to_remap(
        &b0.basis,
        &b0.parts_bytes,
        &b1.basis,
        &b1.parts_bytes,
        &[(d(5), consulted)],
    )
    .unwrap();
    assert_eq!(to_remap, vec![d(5)]);
}

// ---------------------------------------------------------------------------
// Survey report: Sections 2 (S5), 4 (collisions), and 10 (ADL watch list)
// ---------------------------------------------------------------------------

#[test]
#[allow(clippy::too_many_lines)]
fn survey_s5_collisions_and_adl_watch_list_populated() {
    let mut blobs = BTreeMap::new();
    let k_class = d(80);
    let k_friend = d(81);
    let k_fn_arr = d(82);

    // - `legacy::C` has hidden friend `clash` colliding with `acme::clash` (object) -> S5 pins `legacy::C`!
    // - `legacy::swap(int)` moves into `acme` and matches destination ADL call `swap` -> R11 watch list!
    // - `ShadowsFact` records `acme` shadowed in `a.cpp` (R10) -> check `shadowed_roots` too.
    let b_a = put_blob(
        &mut blobs,
        b"/proj/a.cpp",
        vec![
            OwnershipFact {
                entities: vec![
                    own_entry(k_class, KeyKind::Class, "legacy::C", vec![b"legacy".to_vec()]),
                    own_entry(
                        k_fn_arr,
                        KeyKind::Function,
                        "legacy::swap(int)",
                        vec![b"legacy".to_vec()],
                    ),
                ],
                local: vec![],
            }
            .into_row(),
            basic_defined(vec![k_class, k_fn_arr]),
            basic_members_many(&[k_class, k_fn_arr], vec![b"legacy".to_vec()]),
            RootEntitiesFact {
                entities: vec![],
                dest_chain_writes: vec![DestChainWrite {
                    ident: b"swap".to_vec(),
                    is_readonly: false,
                    is_adl_call: true,
                }],
            }
            .into_row(),
            S5DeclsFact {
                movers: vec![
                    S5MoverDecl {
                        key: k_class,
                        unit: k_class,
                        ident: b"C".to_vec(),
                        name: "legacy::C".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                        is_hidden_friend: false,
                        func_relocated_key: None,
                    },
                    S5MoverDecl {
                        key: k_friend,
                        unit: k_class,
                        ident: b"clash".to_vec(),
                        name: "legacy::clash(legacy::C)".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                        is_hidden_friend: true,
                        func_relocated_key: Some(d(84)),
                    },
                    S5MoverDecl {
                        key: k_fn_arr,
                        unit: k_fn_arr,
                        ident: b"swap".to_vec(),
                        name: "legacy::swap(int)".to_owned(),
                        namespace_path: vec![b"legacy".to_vec()],
                        is_hidden_friend: false,
                        func_relocated_key: Some(d(85)),
                    },
                ],
                dest_names: vec![S5DestName {
                    ns_path: vec![b"acme".to_vec()],
                    ident: b"clash".to_vec(),
                    func_key: None,
                    name: "acme::clash".to_owned(),
                }],
            }
            .into_row(),
            NamesFact {
                written: vec![],
                dest_decls: vec![DestDecl {
                    ns_path: vec![b"acme".to_vec()],
                    ident: b"clash".to_vec(),
                    kind: DestDeclKind::Other,
                    is_inline: false,
                }],
                dest_closures: vec![],
            }
            .into_row(),
            ShadowsFact {
                entries: vec![ShadowEntry {
                    ident: b"acme".to_vec(),
                    scope_kind: ShadowScopeKind::Namespace,
                }],
            }
            .into_row(),
        ],
    );

    let shards = VecShards {
        items: vec![(d(6), "/proj/a.cpp".to_owned(), Some(make_shard(d(6), vec![b_a])))],
    };

    let files = BTreeMap::from([(b"/proj/a.cpp".to_vec(), vec![b' '; 200])]);
    let census = collect_census(&shards, Some(b"/proj")).unwrap();
    let survey_handle = SurveyHandle::new();
    let mut opts = FoldOptions::new(rule());
    opts.rules.push(Box::new(SurveyCollector::new(survey_handle.clone())));
    let folded = fold(&shards, &blobs, &files, &mut opts).unwrap();

    // Shadowed root `acme` recorded in `CapturePart`.
    let cap = load_capture(&folded, b"/proj/a.cpp").expect("capture part");
    assert!(cap.is_root_shadowed(b"acme"));
    assert!(!cap.is_root_shadowed(b"legacy"));

    let survey = survey_handle.take().expect("survey snapshot");
    let report = build_report(&folded, &survey, census, &[], Some(b"/proj"));
    let text = report.render_text();
    let json = report.render_json().unwrap();

    // No pending M4-R1b / WP-196 placeholders left!
    assert!(
        !text.contains("pending M4-R1b"),
        "text report must not contain pending M4-R1b:\n{text}"
    );
    assert!(
        !text.contains("pending WP-196"),
        "text report must not contain pending WP-196:\n{text}"
    );

    // Section 2: S5 stay entry present for `legacy::C`.
    assert_eq!(report.stay_set.s5_list.as_deref(), Some(&["legacy::C".to_owned()][..]));
    assert!(text.contains("S5 collision: 1"), "expected S5 collision: 1 in:\n{text}");

    // Section 4: Collisions lists BOTH declarations (and hidden friend's owning unit!).
    assert_eq!(report.collisions.len(), 1);
    assert_eq!(report.collisions[0].mover_decl, "legacy::clash(legacy::C)");
    assert_eq!(report.collisions[0].unit, "legacy::C");
    assert_eq!(report.collisions[0].dest_decl, "acme::clash");
    assert!(
        text.contains(
            "legacy::clash(legacy::C) (a.cpp) collides with acme::clash (a.cpp) [unit legacy::C]"
        ),
        "expected hidden friend collision in:\n{text}"
    );

    // Section 10: ADL watch list lists the arriving `swap` call site!
    assert_eq!(report.adl_watch_list.len(), 1);
    assert_eq!(report.adl_watch_list[0].name, "swap");
    assert_eq!(report.adl_watch_list[0].arriving_functions, vec!["legacy::swap(int)"]);
    assert_eq!(report.adl_watch_list[0].dest_call_files, vec!["a.cpp"]);
    assert!(
        text.contains("swap: arriving [legacy::swap(int)]; destination ADL calls in a.cpp"),
        "expected ADL watch list entry in:\n{text}"
    );

    // JSON carries real arrays (not pending booleans).
    assert!(json.contains("\"collisions\""), "expected collisions in json:\n{json}");
    assert!(json.contains("\"adl_watch_list\""), "expected adl_watch_list in json:\n{json}");
    assert!(json.contains("legacy::clash(legacy::C)"), "expected mover_decl in json:\n{json}");
    assert!(json.contains("legacy::swap(int)"), "expected arriving fn in json:\n{json}");
    assert!(!json.contains("collisions_pending"));
    assert!(!json.contains("adl_watch_list_pending"));
}
