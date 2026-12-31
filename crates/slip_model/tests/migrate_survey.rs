//! Reader guards and canonical round trips for survey fact kinds 16–29
//! (`spec/migrate.md` §2.3, `docs/wp/WP-192.md`).
//!
//! Every new field of every new fact kind has at least one round-trip check and
//! at least one malformed-wire reader-guard rejection row.

use slip_model::Digest;
use slip_model::hash::content_digest;
use slip_model::keys::KeyKind;
use slip_model::migrate::{
    AdlUseEntry, AdlUseHow, AdlUsesFact, AliasEntry, AliasesFact, DIRECTIVE_BEFORE_SAMPLE_MAX,
    DestChainWrite, DestClosureEdge, DestDecl, DestDeclKind, DirectiveEntry, DirectiveScope,
    DirectiveTableFact, DirectiveTokenClass, DirectiveTokenEntry, DirectiveWitnessGap,
    DirectiveWitnessRecord, DirectivesFact, FACT_BLOB_FORMAT, FACT_KIND_ADL_USES,
    FACT_KIND_ALIASES, FACT_KIND_DIRECTIVE_TABLE, FACT_KIND_DIRECTIVES, FACT_KIND_GENERATED,
    FACT_KIND_MACRO_NAMES, FACT_KIND_MACRO_OPENINGS, FACT_KIND_NAMES, FACT_KIND_OWNED_REFS,
    FACT_KIND_READONLY_REFS, FACT_KIND_ROOT_ENTITIES, FACT_KIND_SHADOWS, FACT_KIND_SIGNATURES,
    FACT_KIND_STRINGS_RTTI, FACT_KIND_UNCOVERED, FactBlob, FactRow, GeneratedFact, MacroBodyToken,
    MacroExpansionObs, MacroNameEntry, MacroNamesFact, NamesFact, OwnedRefsFact, ReadOnlyRefEntry,
    ReadOnlyRefsFact, RootEntitiesFact, RootEntityEntry, ShadowEntry, ShadowScopeKind, ShadowsFact,
    SignatureEntry, SignaturesFact, StringsRttiEntry, StringsRttiFact, StringsRttiKind, TokenTier,
    UncoveredCause, UncoveredFact, UncoveredRange, WrittenIdent,
};
use slip_model::wire::{Encoder, ErrorKind};

fn d(n: u8) -> Digest {
    Digest([n; 32])
}

fn ns(parts: &[&[u8]]) -> Vec<Vec<u8>> {
    parts.iter().map(|p| p.to_vec()).collect()
}

fn sample_signatures() -> SignaturesFact {
    SignaturesFact {
        entries: vec![
            SignatureEntry {
                key: d(1),
                name: "hash_value".to_owned(),
                is_operator: false,
                is_hidden_friend: false,
                namespace_path: ns(&[b"legacy"]),
                assoc_unknown: false,
                assoc_entities: vec![d(10), d(20)],
                assoc_namespaces: vec![ns(&[b"legacy"])],
            },
            SignatureEntry {
                key: d(2),
                name: "operator|".to_owned(),
                is_operator: true,
                is_hidden_friend: true,
                namespace_path: ns(&[b"legacy", b"detail"]),
                assoc_unknown: true,
                assoc_entities: vec![],
                assoc_namespaces: vec![],
            },
        ],
    }
}

fn sample_adl_uses() -> AdlUsesFact {
    AdlUsesFact {
        uses: vec![
            AdlUseEntry {
                callee: d(1),
                callee_name: "legacy::swap".to_owned(),
                is_operator: false,
                how: AdlUseHow::Adl,
                op_spelling: String::new(),
                assoc_unknown: false,
                assoc_entities: vec![d(10)],
                assoc_namespaces: vec![ns(&[b"legacy"])],
            },
            AdlUseEntry {
                callee: d(2),
                callee_name: "legacy::operator|".to_owned(),
                is_operator: true,
                how: AdlUseHow::Both,
                op_spelling: "operator|".to_owned(),
                assoc_unknown: false,
                assoc_entities: vec![d(11)],
                assoc_namespaces: vec![ns(&[b"legacy"])],
            },
            AdlUseEntry {
                callee: d(3),
                callee_name: "legacy::operator+".to_owned(),
                is_operator: true,
                how: AdlUseHow::Unqualified,
                op_spelling: "operator+".to_owned(),
                assoc_unknown: true,
                assoc_entities: vec![],
                assoc_namespaces: vec![],
            },
        ],
    }
}

fn sample_names() -> NamesFact {
    NamesFact {
        written: vec![WrittenIdent {
            ident: b"Widget".to_vec(),
            contexts: vec![vec![], ns(&[b"legacy"])],
        }],
        dest_decls: vec![
            DestDecl {
                ns_path: ns(&[b"acme"]),
                ident: b"Other".to_vec(),
                kind: DestDeclKind::Other,
                is_inline: false,
            },
            DestDecl {
                ns_path: ns(&[b"acme"]),
                ident: b"detail".to_vec(),
                kind: DestDeclKind::Namespace,
                is_inline: true,
            },
            DestDecl {
                ns_path: ns(&[b"acme"]),
                ident: b"f".to_vec(),
                kind: DestDeclKind::Function(d(30)),
                is_inline: false,
            },
            DestDecl {
                ns_path: ns(&[b"acme"]),
                ident: b"greedy".to_vec(),
                kind: DestDeclKind::GreedyTemplate(d(31)),
                is_inline: false,
            },
        ],
        dest_closures: vec![DestClosureEdge {
            from_ns: ns(&[b"acme"]),
            to_ns: ns(&[b"acme", b"v2"]),
        }],
    }
}

fn sample_root_entities() -> RootEntitiesFact {
    RootEntitiesFact {
        entities: vec![RootEntityEntry {
            key: d(1),
            unit: d(1),
            kind: KeyKind::Class,
            ident: b"Foo".to_vec(),
            name: "legacy::Foo".to_owned(),
            namespace_path: ns(&[b"legacy"]),
            is_hidden_friend: false,
            is_defined: true,
        }],
        dest_chain_writes: vec![DestChainWrite {
            ident: b"Foo".to_vec(),
            is_readonly: false,
            is_adl_call: true,
        }],
    }
}

fn sample_shadows() -> ShadowsFact {
    ShadowsFact {
        entries: vec![
            ShadowEntry { ident: b"acme".to_vec(), scope_kind: ShadowScopeKind::Class },
            ShadowEntry { ident: b"legacy".to_vec(), scope_kind: ShadowScopeKind::Namespace },
        ],
    }
}

fn sample_directives() -> DirectivesFact {
    DirectivesFact {
        entries: vec![
            DirectiveEntry {
                file_offset: 10,
                unit_pos: 2,
                scope: DirectiveScope::Namespace(vec![]),
                nominated: ns(&[b"legacy"]),
                reached: vec![d(1), d(2)],
                before_sample: vec![d(3)],
                has_more_before: false,
                reached_unkeyed: true,
                before_unkeyed: false,
                before_nested_sample: (4..=11u8).map(d).collect(),
                has_more_before_nested: true,
                before_nested_unkeyed: false,
                witnesses: DirectiveWitnessRecord::Exact {
                    keys: vec![d(1), d(5)],
                    namespaces: vec![ns(&[b"legacy", b"sub"])],
                    unkeyed: true,
                },
                after_sample: vec![d(12)],
                has_more_after: false,
                after_unkeyed: true,
            },
            DirectiveEntry {
                file_offset: 40,
                unit_pos: 10,
                scope: DirectiveScope::Block { end_unit_pos: 25 },
                nominated: ns(&[b"legacy", b"sub"]),
                reached: vec![],
                before_sample: (1..=8u8).map(d).collect(),
                has_more_before: true,
                reached_unkeyed: false,
                before_unkeyed: true,
                before_nested_sample: vec![d(9)],
                has_more_before_nested: false,
                before_nested_unkeyed: true,
                witnesses: DirectiveWitnessRecord::Unknown {
                    reasons: vec![
                        DirectiveWitnessGap::IncompleteRoutes,
                        DirectiveWitnessGap::UnrecordedCandidates,
                    ],
                },
                after_sample: (13..=20u8).map(d).collect(),
                has_more_after: true,
                after_unkeyed: false,
            },
        ],
    }
}

fn sample_directive_table() -> DirectiveTableFact {
    DirectiveTableFact {
        files: vec![b"/src/a.cpp".to_vec()],
        idents: vec![b"Foo".to_vec(), b"bar".to_vec()],
        entries: vec![
            DirectiveTokenEntry {
                unit_pos: 1,
                file_idx: 0,
                lo: 10,
                hi: 13,
                ident_idx: 0,
                tier: TokenTier::Tier0,
                class: DirectiveTokenClass::DeclaringName,
            },
            DirectiveTokenEntry {
                unit_pos: 2,
                file_idx: 0,
                lo: 20,
                hi: 23,
                ident_idx: 1,
                tier: TokenTier::Tier2Owned,
                class: DirectiveTokenClass::Reference(d(5)),
            },
            DirectiveTokenEntry {
                unit_pos: 3,
                file_idx: 0,
                lo: 30,
                hi: 33,
                ident_idx: 1,
                tier: TokenTier::Tier3OrX,
                class: DirectiveTokenClass::Dependent,
            },
        ],
    }
}

fn sample_macro_names() -> MacroNamesFact {
    MacroNamesFact {
        macros: vec![MacroNameEntry {
            name: b"MAKE_LEGACY".to_vec(),
            def_lo: 8,
            def_hi: 42,
            is_readonly: false,
            is_crossing: true,
            body_tokens: vec![MacroBodyToken { lo: 25, hi: 31, spelling: b"legacy".to_vec() }],
            expansion_count: 2,
            expansions: vec![MacroExpansionObs {
                referents: vec![d(1)],
                context_unit: Some(d(2)),
                qualified: true,
            }],
        }],
    }
}

fn sample_aliases() -> AliasesFact {
    AliasesFact {
        aliases: vec![AliasEntry {
            name: b"leg".to_vec(),
            lo: 10,
            hi: 35,
            target: ns(&[b"legacy", b"sub"]),
            reached: vec![d(1), d(4)],
            reached_unkeyed: true,
            context: Some(ns(&[b"legacy"])),
        }],
    }
}

fn sample_uncovered() -> UncoveredFact {
    UncoveredFact {
        entered_only_via_readonly: false,
        ranges: vec![
            UncoveredRange {
                lo: 10,
                hi: 50,
                cause: UncoveredCause::SkippedGroup,
                context_unit: Some(d(1)),
                tokens: vec![b"Foo".to_vec(), b"legacy".to_vec()],
            },
            UncoveredRange {
                lo: 60,
                hi: 80,
                cause: UncoveredCause::UnsubstitutedArg,
                context_unit: None,
                tokens: vec![b"x".to_vec()],
            },
            UncoveredRange {
                lo: 90,
                hi: 110,
                cause: UncoveredCause::UnexpandedMacro,
                context_unit: None,
                tokens: vec![],
            },
        ],
    }
}

fn sample_strings_rtti() -> StringsRttiFact {
    StringsRttiFact {
        entries: vec![
            StringsRttiEntry {
                lo: 10,
                hi: 25,
                line: 2,
                col: 5,
                kind: StringsRttiKind::StringLiteral,
                text: "\"legacy::Foo\"".to_owned(),
            },
            StringsRttiEntry {
                lo: 30,
                hi: 50,
                line: 4,
                col: 12,
                kind: StringsRttiKind::TypeidName,
                text: "typeid(legacy::Foo).name()".to_owned(),
            },
            StringsRttiEntry {
                lo: 60,
                hi: 79,
                line: 6,
                col: 10,
                kind: StringsRttiKind::PrettyFunction,
                text: "__PRETTY_FUNCTION__".to_owned(),
            },
            StringsRttiEntry {
                lo: 90,
                hi: 120,
                line: 8,
                col: 5,
                kind: StringsRttiKind::SymbolLookup,
                text: "dlsym(\"legacy_sym\")".to_owned(),
            },
        ],
    }
}

fn sample_readonly_refs() -> ReadOnlyRefsFact {
    ReadOnlyRefsFact {
        refs: vec![
            ReadOnlyRefEntry { key: d(1), name: "legacy::Foo".to_owned(), line: 3, col: 5 },
            ReadOnlyRefEntry { key: d(1), name: "legacy::Foo".to_owned(), line: 7, col: 10 },
        ],
    }
}

fn sample_generated() -> GeneratedFact {
    GeneratedFact {
        opens_root: false,
        included_in_root: true,
        mentions_root_qualifier: false,
        referenced_keys: vec![d(1), d(2)],
    }
}

#[test]
fn all_survey_facts_round_trip_in_fact_blob_with_future_kinds_admitted() {
    let rows = vec![
        FactRow { kind: 8, payload: b"reserved-8".to_vec() },
        sample_signatures().into_row(),
        sample_adl_uses().into_row(),
        sample_names().into_row(),
        sample_root_entities().into_row(),
        sample_shadows().into_row(),
        sample_directives().into_row(),
        sample_directive_table().into_row(),
        sample_macro_names().into_row(),
        sample_aliases().into_row(),
        sample_uncovered().into_row(),
        sample_strings_rtti().into_row(),
        sample_readonly_refs().into_row(),
        sample_generated().into_row(),
        OwnedRefsFact { incomplete: false, units: vec![d(1), d(2)] }.into_row(),
        FactRow { kind: 30, payload: b"future-30".to_vec() },
    ];
    let blob = FactBlob::new(b"/src/a.h".to_vec(), rows);
    assert_eq!(blob.format, FACT_BLOB_FORMAT);
    let bytes = blob.to_bytes();
    let back = FactBlob::from_bytes(&bytes).unwrap();
    assert_eq!(back, blob);
    assert_eq!(back.content_id(), content_digest(&bytes));
    assert_eq!(
        SignaturesFact::from_bytes(back.row(FACT_KIND_SIGNATURES).unwrap()).unwrap(),
        sample_signatures()
    );
    assert_eq!(
        AdlUsesFact::from_bytes(back.row(FACT_KIND_ADL_USES).unwrap()).unwrap(),
        sample_adl_uses()
    );
    assert_eq!(NamesFact::from_bytes(back.row(FACT_KIND_NAMES).unwrap()).unwrap(), sample_names());
    assert_eq!(
        RootEntitiesFact::from_bytes(back.row(FACT_KIND_ROOT_ENTITIES).unwrap()).unwrap(),
        sample_root_entities()
    );
    assert_eq!(
        ShadowsFact::from_bytes(back.row(FACT_KIND_SHADOWS).unwrap()).unwrap(),
        sample_shadows()
    );
    assert_eq!(
        DirectivesFact::from_bytes(back.row(FACT_KIND_DIRECTIVES).unwrap()).unwrap(),
        sample_directives()
    );
    assert_eq!(
        DirectiveTableFact::from_bytes(back.row(FACT_KIND_DIRECTIVE_TABLE).unwrap()).unwrap(),
        sample_directive_table()
    );
    assert_eq!(
        MacroNamesFact::from_bytes(back.row(FACT_KIND_MACRO_NAMES).unwrap()).unwrap(),
        sample_macro_names()
    );
    assert_eq!(
        AliasesFact::from_bytes(back.row(FACT_KIND_ALIASES).unwrap()).unwrap(),
        sample_aliases()
    );
    assert_eq!(
        UncoveredFact::from_bytes(back.row(FACT_KIND_UNCOVERED).unwrap()).unwrap(),
        sample_uncovered()
    );
    assert_eq!(
        StringsRttiFact::from_bytes(back.row(FACT_KIND_STRINGS_RTTI).unwrap()).unwrap(),
        sample_strings_rtti()
    );
    assert_eq!(
        ReadOnlyRefsFact::from_bytes(back.row(FACT_KIND_READONLY_REFS).unwrap()).unwrap(),
        sample_readonly_refs()
    );
    assert_eq!(
        GeneratedFact::from_bytes(back.row(FACT_KIND_GENERATED).unwrap()).unwrap(),
        sample_generated()
    );
    assert_eq!(back.row(8), Some(b"reserved-8".as_slice()));
    assert_eq!(back.row(30), Some(b"future-30".as_slice()));
    let mut expected = vec![0, 2];
    expected.extend([1; 32]);
    expected.extend([2; 32]);
    assert_eq!(back.row(FACT_KIND_OWNED_REFS), Some(expected.as_slice()));
    assert_eq!(
        OwnedRefsFact::from_bytes(&expected).unwrap(),
        OwnedRefsFact { incomplete: false, units: vec![d(1), d(2)] }
    );
}

#[test]
fn fact_blob_rejects_unknown_macro_opening_fate() {
    let mut payload = Encoder::new();
    payload.count(1).uv(4).uv(8).u8(11);
    let mut blob = Encoder::new();
    blob.uv(FACT_BLOB_FORMAT)
        .bytes(b"/src/a.h")
        .count(1)
        .uv(FACT_KIND_MACRO_OPENINGS)
        .bytes(&payload.into_bytes());
    let error = FactBlob::from_bytes(&blob.into_bytes()).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Malformed);
    assert_eq!(error.what, "unknown macro opening fate");
}

#[test]
fn fact_blob_rejects_malformed_survey_row_for_every_kind_16_to_29() {
    for kind in FACT_KIND_SIGNATURES..=FACT_KIND_OWNED_REFS {
        let mut enc = Encoder::new();
        enc.uv(FACT_BLOB_FORMAT).bytes(b"/src/a.h").count(1).uv(kind).bytes(&[0xff, 0xff]);
        let err = FactBlob::from_bytes(&enc.into_bytes()).unwrap_err();
        assert!(
            matches!(err.kind, ErrorKind::Malformed | ErrorKind::Truncated),
            "kind {kind}: expected malformed/truncated, got {err}"
        );
    }
}

#[test]
fn reader_guards_kind_29_owned_refs() {
    let empty = OwnedRefsFact { incomplete: true, units: vec![] };
    assert_eq!(empty.to_bytes(), [1, 0]);
    assert_eq!(OwnedRefsFact::from_bytes(&[1, 0]).unwrap(), empty);

    let mut descending = vec![1, 2];
    descending.extend([2; 32]);
    descending.extend([1; 32]);
    let mut duplicate = descending.clone();
    duplicate[34..].fill(2);
    for payload in [vec![0, 0], vec![2, 0], vec![1, 0, 0], descending, duplicate] {
        assert_eq!(OwnedRefsFact::from_bytes(&payload).unwrap_err().kind, ErrorKind::Malformed);
    }
}

// ---------------------------------------------------------------------------
// Reader-guard rows: every field of every new fact kind (16..=28)

#[test]
#[allow(clippy::too_many_lines, reason = "per-field reader guard coverage for SignaturesFact")]
fn reader_guards_kind_16_signatures() {
    // Empty entries.
    let mut enc = Encoder::new();
    enc.count(0);
    assert_eq!(
        SignaturesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Empty name.
    let mut enc = Encoder::new();
    enc.count(1)
        .digest(&d(1))
        .str("")
        .u8(0)
        .u8(0)
        .count(1)
        .bytes(b"legacy")
        .u8(0)
        .count(0)
        .count(0);
    assert_eq!(
        SignaturesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Invalid boolean byte for is_operator.
    let mut enc = Encoder::new();
    enc.count(1)
        .digest(&d(1))
        .str("f")
        .u8(2)
        .u8(0)
        .count(1)
        .bytes(b"legacy")
        .u8(0)
        .count(0)
        .count(0);
    assert_eq!(
        SignaturesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Invalid boolean byte for is_hidden_friend.
    let mut enc = Encoder::new();
    enc.count(1)
        .digest(&d(1))
        .str("f")
        .u8(0)
        .u8(7)
        .count(1)
        .bytes(b"legacy")
        .u8(0)
        .count(0)
        .count(0);
    assert_eq!(
        SignaturesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Empty namespace_path.
    let mut enc = Encoder::new();
    enc.count(1).digest(&d(1)).str("f").u8(0).u8(0).count(0).u8(0).count(0).count(0);
    assert_eq!(
        SignaturesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Invalid boolean byte for assoc_unknown.
    let mut enc = Encoder::new();
    enc.count(1)
        .digest(&d(1))
        .str("f")
        .u8(0)
        .u8(0)
        .count(1)
        .bytes(b"legacy")
        .u8(9)
        .count(0)
        .count(0);
    assert_eq!(
        SignaturesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Unsorted assoc_entities.
    let mut enc = Encoder::new();
    enc.count(1)
        .digest(&d(1))
        .str("f")
        .u8(0)
        .u8(0)
        .count(1)
        .bytes(b"legacy")
        .u8(0)
        .count(2)
        .digest(&d(5))
        .digest(&d(2))
        .count(0);
    assert_eq!(
        SignaturesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Unsorted assoc_namespaces.
    let mut enc = Encoder::new();
    enc.count(1)
        .digest(&d(1))
        .str("f")
        .u8(0)
        .u8(0)
        .count(1)
        .bytes(b"legacy")
        .u8(0)
        .count(0)
        .count(2)
        .count(1)
        .bytes(b"z")
        .count(1)
        .bytes(b"a");
    assert_eq!(
        SignaturesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Unsorted entries by key + trailing byte check.
    let mut enc = Encoder::new();
    enc.count(2)
        .digest(&d(2))
        .str("f")
        .u8(0)
        .u8(0)
        .count(1)
        .bytes(b"legacy")
        .u8(0)
        .count(0)
        .count(0)
        .digest(&d(1))
        .str("g")
        .u8(0)
        .u8(0)
        .count(1)
        .bytes(b"legacy")
        .u8(0)
        .count(0)
        .count(0);
    assert_eq!(
        SignaturesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    let mut trailing = sample_signatures().to_bytes();
    trailing.push(0);
    assert_eq!(SignaturesFact::from_bytes(&trailing).unwrap_err().kind, ErrorKind::Malformed);
}

#[test]
fn reader_guards_kind_17_adl_uses() {
    // Empty uses.
    let mut enc = Encoder::new();
    enc.count(0);
    assert_eq!(AdlUsesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // Empty callee_name.
    let mut enc = Encoder::new();
    enc.count(1).digest(&d(1)).str("").u8(0).uv(1).str("").u8(0).count(0).count(0);
    assert_eq!(AdlUsesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // Unlisted AdlUseHow.
    let mut enc = Encoder::new();
    enc.count(1).digest(&d(1)).str("f").u8(0).uv(9).str("").u8(0).count(0).count(0);
    assert_eq!(AdlUsesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // Operator use with empty op_spelling.
    let mut enc = Encoder::new();
    enc.count(1).digest(&d(1)).str("op").u8(1).uv(1).str("").u8(0).count(0).count(0);
    assert_eq!(AdlUsesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // Non-operator use with non-empty op_spelling.
    let mut enc = Encoder::new();
    enc.count(1).digest(&d(1)).str("f").u8(0).uv(1).str("operator+").u8(0).count(0).count(0);
    assert_eq!(AdlUsesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // assoc_unknown == true with non-empty assoc_entities.
    let mut enc = Encoder::new();
    enc.count(1).digest(&d(1)).str("f").u8(0).uv(1).str("").u8(1).count(1).digest(&d(2)).count(0);
    assert_eq!(AdlUsesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // Unsorted uses.
    let mut enc = Encoder::new();
    enc.count(2)
        .digest(&d(2))
        .str("f")
        .u8(0)
        .uv(1)
        .str("")
        .u8(0)
        .count(0)
        .count(0)
        .digest(&d(1))
        .str("f")
        .u8(0)
        .uv(1)
        .str("")
        .u8(0)
        .count(0)
        .count(0);
    assert_eq!(AdlUsesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    let mut trailing = sample_adl_uses().to_bytes();
    trailing.push(0);
    assert_eq!(AdlUsesFact::from_bytes(&trailing).unwrap_err().kind, ErrorKind::Malformed);
}

#[test]
fn reader_guards_kind_18_names() {
    // Completely empty NamesFact.
    let mut enc = Encoder::new();
    enc.count(0).count(0).count(0);
    assert_eq!(NamesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // WrittenIdent with empty ident.
    let mut enc = Encoder::new();
    enc.count(1).bytes(b"").count(1).count(0).count(0).count(0);
    assert_eq!(NamesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // WrittenIdent with empty contexts.
    let mut enc = Encoder::new();
    enc.count(1).bytes(b"Foo").count(0).count(0).count(0);
    assert_eq!(NamesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // DestDecl with unlisted kind tag.
    let mut enc = Encoder::new();
    enc.count(0).count(1).count(1).bytes(b"acme").bytes(b"x").uv(99).u8(0).count(0);
    assert_eq!(NamesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // DestDecl with is_inline=true on non-Namespace.
    let mut enc = Encoder::new();
    enc.count(0).count(1).count(1).bytes(b"acme").bytes(b"x").uv(4).u8(1).count(0);
    assert_eq!(NamesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // DestClosureEdge with from_ns == to_ns.
    let mut enc = Encoder::new();
    enc.count(0).count(0).count(1).count(1).bytes(b"acme").count(1).bytes(b"acme");
    assert_eq!(NamesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    let mut trailing = sample_names().to_bytes();
    trailing.push(0);
    assert_eq!(NamesFact::from_bytes(&trailing).unwrap_err().kind, ErrorKind::Malformed);
}

#[test]
fn reader_guards_kind_19_root_entities() {
    // Empty fact.
    let mut enc = Encoder::new();
    enc.count(0).count(0);
    assert_eq!(
        RootEntitiesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Unlisted KeyKind.
    let mut enc = Encoder::new();
    enc.count(1)
        .digest(&d(1))
        .digest(&d(1))
        .uv(999)
        .bytes(b"Foo")
        .str("legacy::Foo")
        .count(1)
        .bytes(b"legacy")
        .u8(0)
        .u8(1)
        .count(0);
    assert_eq!(
        RootEntitiesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Empty name.
    let mut enc = Encoder::new();
    enc.count(1)
        .digest(&d(1))
        .digest(&d(1))
        .uv(KeyKind::Class as u64)
        .bytes(b"Foo")
        .str("")
        .count(1)
        .bytes(b"legacy")
        .u8(0)
        .u8(1)
        .count(0);
    assert_eq!(
        RootEntitiesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // DestChainWrite with empty ident.
    let mut enc = Encoder::new();
    enc.count(0).count(1).bytes(b"").u8(0).u8(0);
    assert_eq!(
        RootEntitiesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    let mut trailing = sample_root_entities().to_bytes();
    trailing.push(0);
    assert_eq!(RootEntitiesFact::from_bytes(&trailing).unwrap_err().kind, ErrorKind::Malformed);
}

#[test]
fn reader_guards_kind_20_shadows() {
    // Empty.
    let mut enc = Encoder::new();
    enc.count(0);
    assert_eq!(ShadowsFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // Empty ident.
    let mut enc = Encoder::new();
    enc.count(1).bytes(b"").uv(1);
    assert_eq!(ShadowsFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // Unlisted ShadowScopeKind.
    let mut enc = Encoder::new();
    enc.count(1).bytes(b"legacy").uv(42);
    assert_eq!(ShadowsFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // Duplicate entry.
    let mut enc = Encoder::new();
    enc.count(2).bytes(b"legacy").uv(1).bytes(b"legacy").uv(1);
    assert_eq!(ShadowsFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    let mut trailing = sample_shadows().to_bytes();
    trailing.push(0);
    assert_eq!(ShadowsFact::from_bytes(&trailing).unwrap_err().kind, ErrorKind::Malformed);
}

#[test]
fn reader_guards_kind_21_directives() {
    // Empty.
    let mut enc = Encoder::new();
    enc.count(0);
    assert_eq!(
        DirectivesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Unlisted scope tag.
    let mut enc = Encoder::new();
    enc.count(1).uv(10).uv(5).uv(9).count(1).bytes(b"legacy").count(0).count(0).u8(0);
    assert_eq!(
        DirectivesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Block scope with end_unit_pos < unit_pos.
    let mut enc = Encoder::new();
    enc.count(1).uv(10).uv(20).uv(2).uv(10).count(1).bytes(b"legacy").count(0).count(0).u8(0);
    assert_eq!(
        DirectivesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // before_sample exceeds DIRECTIVE_BEFORE_SAMPLE_MAX (8).
    let mut enc = Encoder::new();
    enc.count(1).uv(10).uv(1).uv(1).count(0).count(1).bytes(b"legacy").count(0);
    enc.count(DIRECTIVE_BEFORE_SAMPLE_MAX + 1);
    for i in 1..=(DIRECTIVE_BEFORE_SAMPLE_MAX + 1) as u8 {
        enc.digest(&d(i));
    }
    enc.u8(1);
    assert_eq!(
        DirectivesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // has_more_before=true with fewer than 8 sample keys.
    let mut enc = Encoder::new();
    enc.count(1)
        .uv(10)
        .uv(1)
        .uv(1)
        .count(0)
        .count(1)
        .bytes(b"legacy")
        .count(0)
        .count(1)
        .digest(&d(1))
        .u8(1)
        .u8(0)
        .u8(0);
    assert_eq!(
        DirectivesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Invalid boolean byte on reached_unkeyed (WA3 reader guard).
    let mut enc = Encoder::new();
    enc.count(1)
        .uv(10)
        .uv(1)
        .uv(1)
        .count(0)
        .count(1)
        .bytes(b"legacy")
        .count(0)
        .count(0)
        .u8(0)
        .u8(2)
        .u8(0);
    assert_eq!(
        DirectivesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Invalid boolean byte on before_unkeyed (WA3 reader guard).
    let mut enc = Encoder::new();
    enc.count(1)
        .uv(10)
        .uv(1)
        .uv(1)
        .count(0)
        .count(1)
        .bytes(b"legacy")
        .count(0)
        .count(0)
        .u8(0)
        .u8(0)
        .u8(2);
    assert_eq!(
        DirectivesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Truncated pre-WA3 encoding (missing reached_unkeyed/before_unkeyed).
    let mut enc = Encoder::new();
    enc.count(1).uv(10).uv(1).uv(1).count(0).count(1).bytes(b"legacy").count(0).count(0).u8(0);
    assert_eq!(
        DirectivesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Truncated
    );

    let mut trailing = sample_directives().to_bytes();
    trailing.push(0);
    assert_eq!(DirectivesFact::from_bytes(&trailing).unwrap_err().kind, ErrorKind::Malformed);
}

#[test]
fn wp320_nested_directive_sample_requires_complete_bounded_evidence() {
    let legacy_entry = || {
        let mut enc = Encoder::new();
        enc.count(1)
            .uv(10)
            .uv(1)
            .uv(1)
            .count(0)
            .count(1)
            .bytes(b"legacy")
            .count(0)
            .count(0)
            .u8(0)
            .u8(0)
            .u8(0);
        enc
    };
    assert_eq!(
        DirectivesFact::from_bytes(&legacy_entry().into_bytes()).unwrap_err().kind,
        ErrorKind::Truncated,
    );
    for (keys, more) in [(vec![d(1)], 1), ((1..=9).map(d).collect(), 0), (vec![d(1), d(1)], 0)] {
        let mut enc = legacy_entry();
        enc.count(keys.len());
        for key in keys {
            enc.digest(&key);
        }
        enc.u8(more).u8(0);
        assert_eq!(
            DirectivesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
            ErrorKind::Malformed,
        );
    }
}

/// WP-255: every directive entry carries Kiln's witness answer; an entry without
/// it, an unknown answer without a reason, an unlisted reason or tag, and unsorted
/// lists are rejected.
#[test]
fn wp255_directive_witness_trailer_is_required_and_canonical() {
    let entry = || {
        let mut enc = Encoder::new();
        enc.count(1)
            .uv(10)
            .uv(1)
            .uv(1)
            .count(0)
            .count(1)
            .bytes(b"legacy")
            .count(0)
            .count(0)
            .u8(0)
            .u8(0)
            .u8(0)
            .count(0)
            .u8(0)
            .u8(0);
        enc
    };
    assert_eq!(
        DirectivesFact::from_bytes(&entry().into_bytes()).unwrap_err().kind,
        ErrorKind::Truncated,
    );
    let mut ok = entry();
    ok.uv(1).count(0).count(0).u8(0).count(0).u8(0).u8(0);
    let fact = DirectivesFact::from_bytes(&ok.into_bytes()).unwrap();
    assert_eq!(fact.entries[0].witnesses, DirectiveWitnessRecord::none());
    let mut ok = entry();
    ok.uv(2).count(1).uv(11).count(0).u8(0).u8(0);
    let fact = DirectivesFact::from_bytes(&ok.into_bytes()).unwrap();
    assert_eq!(
        fact.entries[0].witnesses,
        DirectiveWitnessRecord::Unknown {
            reasons: vec![DirectiveWitnessGap::UnrecordedCandidates]
        }
    );
    let bad: [&dyn Fn(&mut Encoder); 6] = [
        &|e| {
            e.uv(3);
        },
        &|e| {
            e.uv(2).count(0);
        },
        &|e| {
            e.uv(2).count(1).uv(12);
        },
        &|e| {
            e.uv(2).count(2).uv(4).uv(4);
        },
        &|e| {
            e.uv(1).count(2).digest(&d(2)).digest(&d(1)).count(0).u8(0);
        },
        &|e| {
            e.uv(1).count(0).count(1).count(0).u8(0);
        },
    ];
    for write in bad {
        let mut enc = entry();
        write(&mut enc);
        assert_eq!(
            DirectivesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
            ErrorKind::Malformed,
        );
    }
    let mut fact = sample_directives();
    fact.entries[1].witnesses = DirectiveWitnessRecord::Unknown { reasons: vec![] };
    assert!(fact.validate().is_err());
    for (code, gap) in (1..).zip(DirectiveWitnessGap::ALL) {
        assert_eq!(DirectiveWitnessGap::from_code(code), Some(gap));
        assert_eq!(gap as u64, code);
    }
}

/// WP-266: every directive entry carries its later members in or below the
/// nominee; an entry without them, an overfull or unsorted sample, and `has_more`
/// with fewer than eight keys are rejected.
#[test]
fn wp266_directive_after_trailer_is_required_and_bounded() {
    let entry = || {
        let mut enc = Encoder::new();
        enc.count(1)
            .uv(10)
            .uv(1)
            .uv(1)
            .count(0)
            .count(1)
            .bytes(b"legacy")
            .count(0)
            .count(0)
            .u8(0)
            .u8(0)
            .u8(0)
            .count(0)
            .u8(0)
            .u8(0)
            .uv(1)
            .count(0)
            .count(0)
            .u8(0);
        enc
    };
    assert_eq!(
        DirectivesFact::from_bytes(&entry().into_bytes()).unwrap_err().kind,
        ErrorKind::Truncated,
    );
    let mut ok = entry();
    ok.count(1).digest(&d(7)).u8(0).u8(1);
    let fact = DirectivesFact::from_bytes(&ok.into_bytes()).unwrap();
    assert_eq!(fact.entries[0].after_sample, [d(7)]);
    assert!(!fact.entries[0].has_more_after && fact.entries[0].after_unkeyed);
    for (keys, more) in [(vec![d(1)], 1), ((1..=9).map(d).collect(), 0), (vec![d(2), d(1)], 0)] {
        let mut enc = entry();
        enc.count(keys.len());
        for key in keys {
            enc.digest(&key);
        }
        enc.u8(more).u8(0);
        assert_eq!(
            DirectivesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
            ErrorKind::Malformed,
        );
    }
    let mut fact = sample_directives();
    fact.entries[0].has_more_after = true;
    assert!(fact.validate().is_err());
}

#[test]
#[allow(clippy::too_many_lines, reason = "per-field reader guard coverage for DirectiveTableFact")]
fn reader_guards_kind_22_directive_table() {
    // No files.
    let mut enc = Encoder::new();
    enc.count(0).count(1).bytes(b"x").count(0);
    assert_eq!(
        DirectiveTableFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Non-canonical file path.
    let mut enc = Encoder::new();
    enc.count(1)
        .bytes(b"relative/a.cpp")
        .count(1)
        .bytes(b"x")
        .count(1)
        .uv(0)
        .uv(0)
        .uv(1)
        .uv(2)
        .uv(0)
        .uv(1)
        .uv(1);
    assert_eq!(
        DirectiveTableFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // file_idx out of range.
    let mut enc = Encoder::new();
    enc.count(1)
        .bytes(b"/a.cpp")
        .count(1)
        .bytes(b"x")
        .count(1)
        .uv(0)
        .uv(1)
        .uv(1)
        .uv(2)
        .uv(0)
        .uv(1)
        .uv(1);
    assert_eq!(
        DirectiveTableFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // ident_idx out of range.
    let mut enc = Encoder::new();
    enc.count(1)
        .bytes(b"/a.cpp")
        .count(1)
        .bytes(b"x")
        .count(1)
        .uv(0)
        .uv(0)
        .uv(1)
        .uv(2)
        .uv(1)
        .uv(1)
        .uv(1);
    assert_eq!(
        DirectiveTableFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // lo >= hi.
    let mut enc = Encoder::new();
    enc.count(1)
        .bytes(b"/a.cpp")
        .count(1)
        .bytes(b"x")
        .count(1)
        .uv(0)
        .uv(0)
        .uv(5)
        .uv(5)
        .uv(0)
        .uv(1)
        .uv(1);
    assert_eq!(
        DirectiveTableFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Unlisted TokenTier.
    let mut enc = Encoder::new();
    enc.count(1)
        .bytes(b"/a.cpp")
        .count(1)
        .bytes(b"x")
        .count(1)
        .uv(0)
        .uv(0)
        .uv(1)
        .uv(2)
        .uv(0)
        .uv(9)
        .uv(1);
    assert_eq!(
        DirectiveTableFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Unlisted DirectiveTokenClass.
    let mut enc = Encoder::new();
    enc.count(1)
        .bytes(b"/a.cpp")
        .count(1)
        .bytes(b"x")
        .count(1)
        .uv(0)
        .uv(0)
        .uv(1)
        .uv(2)
        .uv(0)
        .uv(1)
        .uv(9);
    assert_eq!(
        DirectiveTableFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    let mut trailing = sample_directive_table().to_bytes();
    trailing.push(0);
    assert_eq!(DirectiveTableFact::from_bytes(&trailing).unwrap_err().kind, ErrorKind::Malformed);
}

#[test]
fn reader_guards_kind_23_macro_names() {
    // Empty.
    let mut enc = Encoder::new();
    enc.count(0);
    assert_eq!(
        MacroNamesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Empty name.
    let mut enc = Encoder::new();
    enc.count(1).bytes(b"").uv(1).uv(2).u8(0).u8(0).count(0).uv(0).count(0);
    assert_eq!(
        MacroNamesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // def_lo > def_hi.
    let mut enc = Encoder::new();
    enc.count(1).bytes(b"M").uv(10).uv(5).u8(0).u8(0).count(0).uv(0).count(0);
    assert_eq!(
        MacroNamesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // MacroBodyToken lo >= hi.
    let mut enc = Encoder::new();
    enc.count(1)
        .bytes(b"M")
        .uv(1)
        .uv(10)
        .u8(0)
        .u8(0)
        .count(1)
        .uv(5)
        .uv(5)
        .bytes(b"x")
        .uv(0)
        .count(0);
    assert_eq!(
        MacroNamesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Invalid optional tag on context_unit.
    let mut enc = Encoder::new();
    enc.count(1).bytes(b"M").uv(1).uv(10).u8(0).u8(0).count(0).uv(1).count(1).count(0).u8(2).u8(0);
    assert_eq!(
        MacroNamesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    let mut trailing = sample_macro_names().to_bytes();
    trailing.push(0);
    assert_eq!(MacroNamesFact::from_bytes(&trailing).unwrap_err().kind, ErrorKind::Malformed);
}

#[test]
fn reader_guards_kind_24_aliases() {
    // Empty.
    let mut enc = Encoder::new();
    enc.count(0);
    assert_eq!(AliasesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // Empty alias name.
    let mut enc = Encoder::new();
    enc.count(1).bytes(b"").uv(1).uv(5).count(1).bytes(b"legacy").count(0);
    assert_eq!(AliasesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // lo >= hi.
    let mut enc = Encoder::new();
    enc.count(1).bytes(b"leg").uv(5).uv(5).count(1).bytes(b"legacy").count(0);
    assert_eq!(AliasesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // Empty target path.
    let mut enc = Encoder::new();
    enc.count(1).bytes(b"leg").uv(1).uv(5).count(0).count(0);
    assert_eq!(AliasesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // Unsorted reached digests.
    let mut enc = Encoder::new();
    enc.count(1)
        .bytes(b"leg")
        .uv(1)
        .uv(5)
        .count(1)
        .bytes(b"legacy")
        .count(2)
        .digest(&d(2))
        .digest(&d(1))
        .u8(0);
    assert_eq!(AliasesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // Invalid boolean byte on reached_unkeyed (WA3 reader guard).
    let mut enc = Encoder::new();
    enc.count(1).bytes(b"leg").uv(1).uv(5).count(1).bytes(b"legacy").count(0).u8(2);
    assert_eq!(AliasesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // Truncated pre-WA3 encoding (missing reached_unkeyed).
    let mut enc = Encoder::new();
    enc.count(1).bytes(b"leg").uv(1).uv(5).count(1).bytes(b"legacy").count(0);
    assert_eq!(AliasesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Truncated);

    // Truncated pre-FR2 encoding (missing context, WB2 reader guard).
    let mut enc = Encoder::new();
    enc.count(1).bytes(b"leg").uv(1).uv(5).count(1).bytes(b"legacy").count(0).u8(0);
    assert_eq!(AliasesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Truncated);

    // Invalid context tag.
    let mut enc = Encoder::new();
    enc.count(1).bytes(b"leg").uv(1).uv(5).count(1).bytes(b"legacy").count(0).u8(0).u8(2);
    assert_eq!(AliasesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // Context path with an empty component.
    let mut enc = Encoder::new();
    enc.count(1).bytes(b"leg").uv(1).uv(5).count(1).bytes(b"legacy").count(0).u8(0).u8(1);
    enc.count(1).bytes(b"");
    assert_eq!(AliasesFact::from_bytes(&enc.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // Global (empty context path) and block scope (no context) both decode.
    for context in [Some(Vec::new()), None] {
        let f = AliasesFact {
            aliases: vec![AliasEntry {
                name: b"leg".to_vec(),
                lo: 1,
                hi: 5,
                target: ns(&[b"legacy"]),
                reached: vec![],
                reached_unkeyed: false,
                context: context.clone(),
            }],
        };
        assert_eq!(AliasesFact::from_bytes(&f.to_bytes()).unwrap(), f);
    }

    let mut trailing = sample_aliases().to_bytes();
    trailing.push(0);
    assert_eq!(AliasesFact::from_bytes(&trailing).unwrap_err().kind, ErrorKind::Malformed);
}

#[test]
fn reader_guards_kind_25_uncovered() {
    // Empty ranges IS valid for UncoveredFact (intersection witness!).
    let empty_ok = UncoveredFact { entered_only_via_readonly: true, ranges: vec![] };
    assert_eq!(UncoveredFact::from_bytes(&empty_ok.to_bytes()).unwrap(), empty_ok);

    // Invalid entered_only_via_readonly bool.
    let mut enc = Encoder::new();
    enc.u8(2).count(0);
    assert_eq!(
        UncoveredFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Range lo >= hi.
    let mut enc = Encoder::new();
    enc.u8(0).count(1).uv(10).uv(10).uv(1).u8(0).count(0);
    assert_eq!(
        UncoveredFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Unlisted UncoveredCause.
    let mut enc = Encoder::new();
    enc.u8(0).count(1).uv(10).uv(20).uv(9).u8(0).count(0);
    assert_eq!(
        UncoveredFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Unsorted tokens.
    let mut enc = Encoder::new();
    enc.u8(0).count(1).uv(10).uv(20).uv(1).u8(0).count(2).bytes(b"b").bytes(b"a");
    assert_eq!(
        UncoveredFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Empty token.
    let mut enc = Encoder::new();
    enc.u8(0).count(1).uv(10).uv(20).uv(1).u8(0).count(1).bytes(b"");
    assert_eq!(
        UncoveredFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    let mut trailing = sample_uncovered().to_bytes();
    trailing.push(0);
    assert_eq!(UncoveredFact::from_bytes(&trailing).unwrap_err().kind, ErrorKind::Malformed);
}

#[test]
fn reader_guards_kind_26_strings_rtti() {
    // Empty.
    let mut enc = Encoder::new();
    enc.count(0);
    assert_eq!(
        StringsRttiFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // lo > hi.
    let mut enc = Encoder::new();
    enc.count(1).uv(20).uv(10).uv(1).uv(1).uv(1).str("x");
    assert_eq!(
        StringsRttiFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // line == 0.
    let mut enc = Encoder::new();
    enc.count(1).uv(10).uv(20).uv(0).uv(1).uv(1).str("x");
    assert_eq!(
        StringsRttiFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Unlisted StringsRttiKind.
    let mut enc = Encoder::new();
    enc.count(1).uv(10).uv(20).uv(1).uv(1).uv(9).str("x");
    assert_eq!(
        StringsRttiFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Empty text.
    let mut enc = Encoder::new();
    enc.count(1).uv(10).uv(20).uv(1).uv(1).uv(1).str("");
    assert_eq!(
        StringsRttiFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    let mut trailing = sample_strings_rtti().to_bytes();
    trailing.push(0);
    assert_eq!(StringsRttiFact::from_bytes(&trailing).unwrap_err().kind, ErrorKind::Malformed);
}

#[test]
fn reader_guards_kind_27_readonly_refs() {
    // Empty.
    let mut enc = Encoder::new();
    enc.count(0);
    assert_eq!(
        ReadOnlyRefsFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Empty name.
    let mut enc = Encoder::new();
    enc.count(1).digest(&d(1)).str("").uv(1).uv(1);
    assert_eq!(
        ReadOnlyRefsFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // line == 0 or col == 0.
    let mut enc = Encoder::new();
    enc.count(1).digest(&d(1)).str("legacy::A").uv(0).uv(1);
    assert_eq!(
        ReadOnlyRefsFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Unsorted refs.
    let mut enc = Encoder::new();
    enc.count(2)
        .digest(&d(2))
        .str("legacy::B")
        .uv(1)
        .uv(1)
        .digest(&d(1))
        .str("legacy::A")
        .uv(1)
        .uv(1);
    assert_eq!(
        ReadOnlyRefsFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    let mut trailing = sample_readonly_refs().to_bytes();
    trailing.push(0);
    assert_eq!(ReadOnlyRefsFact::from_bytes(&trailing).unwrap_err().kind, ErrorKind::Malformed);
}

#[test]
fn reader_guards_kind_28_generated() {
    // Invalid opens_root bool.
    let mut enc = Encoder::new();
    enc.u8(2).u8(0).u8(0).count(0);
    assert_eq!(
        GeneratedFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Invalid included_in_root bool.
    let mut enc = Encoder::new();
    enc.u8(0).u8(2).u8(0).count(0);
    assert_eq!(
        GeneratedFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Invalid mentions_root_qualifier bool.
    let mut enc = Encoder::new();
    enc.u8(0).u8(0).u8(2).count(0);
    assert_eq!(
        GeneratedFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Unsorted referenced_keys.
    let mut enc = Encoder::new();
    enc.u8(0).u8(1).u8(0).count(2).digest(&d(5)).digest(&d(1));
    assert_eq!(
        GeneratedFact::from_bytes(&enc.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    let mut trailing = sample_generated().to_bytes();
    trailing.push(0);
    assert_eq!(GeneratedFact::from_bytes(&trailing).unwrap_err().kind, ErrorKind::Malformed);
}

/// WP-305 (U1): basis extension 21 round-trips, `at` finds an entry or `None`
/// (`keep`), and the reader rejects each malformed shape.
#[test]
fn basis_ext_21_directive_decisions_round_trip_and_guards() {
    use slip_model::migrate::{DirectiveAfter, DirectiveDecision, DirectiveDecisions};
    let dec = DirectiveDecisions {
        entries: vec![
            DirectiveDecision {
                file_offset: 3,
                after: DirectiveAfter::Retarget,
                shared_pair: false,
                subjects: vec![],
            },
            DirectiveDecision {
                file_offset: 40,
                after: DirectiveAfter::Pair,
                shared_pair: true,
                subjects: vec![(d(1), "legacy::S".to_owned()), (d(2), "legacy::f()".to_owned())],
            },
            DirectiveDecision {
                file_offset: 45,
                after: DirectiveAfter::RefuseVisibility,
                shared_pair: false,
                subjects: vec![(d(2), "legacy::f()".to_owned())],
            },
            // WP-343: a pair behind its guard, code 4.
            DirectiveDecision {
                file_offset: 50,
                after: DirectiveAfter::PairGuarded,
                shared_pair: false,
                subjects: vec![(d(3), "legacy::g()".to_owned())],
            },
        ],
    };
    dec.validate().unwrap();
    let back = DirectiveDecisions::from_bytes(&dec.to_bytes()).unwrap();
    assert_eq!(back, dec);
    assert_eq!(back.at(40).map(|e| e.after), Some(DirectiveAfter::Pair));
    assert_eq!(back.at(50).map(|e| e.after), Some(DirectiveAfter::PairGuarded));
    assert_eq!(DirectiveAfter::PairGuarded.code(), 4);
    assert!(DirectiveAfter::PairGuarded.is_pair() && DirectiveAfter::Pair.is_pair());
    assert!(back.at(4).is_none());

    let bad = |entries: &[(u64, u64, &[u8])]| {
        let mut enc = Encoder::new();
        enc.count(entries.len());
        for &(off, code, subj) in entries {
            enc.uv(off).uv(code).count(subj.len());
            for &k in subj {
                enc.digest(&d(k)).str("x");
            }
        }
        DirectiveDecisions::from_bytes(&enc.into_bytes()).unwrap_err().kind
    };
    // Empty; a Keep entry; an unlisted code; not ascending; a Pair with no subject;
    // a Retarget with one; subjects not ascending.
    assert_eq!(bad(&[]), ErrorKind::Malformed);
    assert_eq!(bad(&[(1, 0, &[])]), ErrorKind::Malformed);
    assert_eq!(bad(&[(1, 9, &[])]), ErrorKind::Malformed);
    assert_eq!(bad(&[(1, 16, &[])]), ErrorKind::Malformed);
    assert_eq!(bad(&[(5, 1, &[]), (5, 1, &[])]), ErrorKind::Malformed);
    assert_eq!(bad(&[(1, 2, &[])]), ErrorKind::Malformed);
    assert_eq!(bad(&[(1, 3, &[])]), ErrorKind::Malformed);
    assert_eq!(bad(&[(1, 4, &[])]), ErrorKind::Malformed);
    assert_eq!(bad(&[(1, 1, &[1])]), ErrorKind::Malformed);
    assert_eq!(bad(&[(1, 2, &[2, 1])]), ErrorKind::Malformed);
}

/// `spec/migrate.md` §2.2, the U3 decision (WP-1036).
#[test]
fn basis_ext_43_split_aliases_round_trip_and_guards() {
    use slip_model::migrate::{BASIS_FILE_EXT_SPLIT_ALIASES, SplitAliases};
    let split = SplitAliases(vec![3, 40]);
    let row = split.into_row();
    assert_eq!(row.kind, BASIS_FILE_EXT_SPLIT_ALIASES);
    assert_eq!(SplitAliases::from_bytes(&row.payload).unwrap(), split);
    for bad in [&[][..], &[5, 5], &[5, 3]] {
        let row = SplitAliases(bad.to_vec()).into_row();
        let error = SplitAliases::from_bytes(&row.payload).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Malformed, "{bad:?}");
    }
}

#[test]
fn basis_ext_24_alias_moves_round_trip_and_guards() {
    use slip_model::migrate::{AliasMove, AliasMoves};
    let named = |k: u8| (d(k), "legacy::f()".to_owned());
    let moves = AliasMoves {
        entries: vec![
            AliasMove { lo: 3, subjects: vec![named(1)] },
            AliasMove { lo: 40, subjects: vec![named(1), named(2)] },
        ],
    };
    moves.validate().unwrap();
    let back = AliasMoves::from_bytes(&moves.to_bytes()).unwrap();
    assert_eq!(back, moves);
    assert_eq!(back.at(40), Some(&moves.entries[1].subjects[..]));
    // An alias that is not listed keeps its text.
    assert_eq!(back.at(4), None);

    let bad = |entries: &[(u64, &[u8])]| {
        let mut enc = Encoder::new();
        enc.count(entries.len());
        for &(lo, subjects) in entries {
            enc.uv(lo).count(subjects.len());
            for &k in subjects {
                enc.digest(&d(k)).str("x");
            }
        }
        AliasMoves::from_bytes(&enc.into_bytes()).unwrap_err().kind
    };
    assert_eq!(bad(&[]), ErrorKind::Malformed);
    assert_eq!(bad(&[(3, &[])]), ErrorKind::Malformed);
    assert_eq!(bad(&[(5, &[1]), (5, &[1])]), ErrorKind::Malformed);
    assert_eq!(bad(&[(5, &[1]), (3, &[1])]), ErrorKind::Malformed);
    assert_eq!(bad(&[(3, &[2, 1])]), ErrorKind::Malformed);
    assert_eq!(bad(&[(3, &[1, 1])]), ErrorKind::Malformed);
}
