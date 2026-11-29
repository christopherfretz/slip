//! Reader guards and round trips for namespace migration formats
//! (`spec/migrate.md`, `spec/model.md` §5.1 & §8; work package WP-175).

use std::collections::BTreeMap;

use slip_model::container::{TRAILER_LEN, Writer};
use slip_model::formats::{content_id, dump, undump};
use slip_model::hash::content_digest;
use slip_model::json;
use slip_model::keys::KeyKind;
use slip_model::migrate::{
    BASIS_PART_FORMAT, BarrierKind, BasisFilePartRef, BasisLookup, BasisPartLoader, BasisRoot,
    BlockDecision, BlockDisposition, BlockRefusal, BlockRefusalKind, Consulted, DeclaredOnlyMember,
    DefinedFact, ExistingEntry, ExistingFact, FACT_BLOB_FORMAT, FACT_KIND_DEFINED,
    FACT_KIND_EXISTING, FACT_KIND_MEMBERS, FACT_KIND_ONLY_BY_INCLUSION, FACT_KIND_OWNERSHIP,
    FACT_KIND_PRIMARIES, FACT_KIND_USED_DECLARED_ONLY, FactBlob, FactRow, Facts, FileBasisPart,
    LocalResident, MemberBarrier, MemberUnit, MembersFact, MigrateRule, NamespaceOpening,
    OnlyByInclusionFact, OwnershipEntry, OwnershipFact, PinsPart, Policy, PolicyEntry, PolicyKind,
    PrimariesFact, PrimaryLink, ResidentsPart, StayEntry, StayReason, StaySetPart, StayerRun,
    UsedDeclaredOnlyFact, consult_block_key, consult_file_ext_key, consult_pin_key,
    consult_resident_key, consult_resident_local_key, consult_root_ext_key, consult_stay_key,
    local_unit_key, normalise_signature,
};
use slip_model::wire::{Encoder, ErrorKind};
use slip_model::{Counter, Digest, Outcome, Phase, Shard, Status};

fn d(n: u8) -> Digest {
    Digest([n; 32])
}

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

fn base_map_shard() -> Shard {
    Shard {
        observer: d(0x11),
        phase: Phase::Map,
        round: 1,
        outcome: Outcome { status: Status::Ok, errors: 0, warnings: 0, message: String::new() },
        inputs: None,
        counters: vec![Counter { name: "inputs.files".to_owned(), value: 1 }],
        digests: None,
        verdict: None,
        edits: None,
        binding: None,
        rule_use: None,
        spellings: None,
        names: None,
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
    }
}

// ---------------------------------------------------------------------------
// Policy text parser (spec/migrate.md §7)

#[test]
fn policy_parse_canonical_and_errors() {
    let text = "\
# comment line
stay ::legacy::KeepMe
stay ::legacy::internal::*  # inline comment

moves legacy::ExternFn
adl-hook swap
";
    let p = Policy::parse(text).unwrap();
    assert_eq!(
        p.entries,
        vec![
            PolicyEntry { kind: PolicyKind::Stay, target: "legacy::KeepMe".to_owned() },
            PolicyEntry { kind: PolicyKind::Stay, target: "legacy::internal::*".to_owned() },
            PolicyEntry { kind: PolicyKind::Moves, target: "legacy::ExternFn".to_owned() },
            PolicyEntry { kind: PolicyKind::AdlHook, target: "swap".to_owned() },
        ]
    );
    // Order of lines in the file does not change the parsed policy.
    let reordered = "\
adl-hook swap
moves legacy::ExternFn
stay legacy::internal::*
stay legacy::KeepMe
";
    assert_eq!(Policy::parse(reordered).unwrap(), p);

    // S2 & MF-C (`09` §3.1, WP-178 ruling 4): withdrawn `stay-namespace`, `allow-overload`, and
    // any other unknown directive are rejected as `policy: <trimmed-line>: unknown entry`.
    let e = Policy::parse("\n  bogus legacy::X  # trailing comment\n").unwrap_err();
    assert_eq!(e.line, 2);
    assert_eq!(e.to_string(), "policy: bogus legacy::X: unknown entry");

    let e = Policy::parse("stay-namespace legacy::internal\n").unwrap_err();
    assert_eq!(e.line, 1);
    assert_eq!(e.to_string(), "policy: stay-namespace legacy::internal: unknown entry");

    let e = Policy::parse("# header\n\nallow-overload legacy::swap\n").unwrap_err();
    assert_eq!(e.line, 3);
    assert_eq!(e.to_string(), "policy: allow-overload legacy::swap: unknown entry");

    let e = Policy::parse("stay\n").unwrap_err();
    assert_eq!(e.line, 1);

    let e = Policy::parse("stay legacy::class::*\n").unwrap_err();
    assert_eq!(e.line, 1);

    let e = Policy::parse("stay legacy::A\nstay ::legacy::A\n").unwrap_err();
    assert_eq!(e.line, 2);
    assert!(e.message.contains("duplicate"), "{e}");

    // `stay ::legacy::compat::*` canonicalises leading `::` and deduplicates.
    let wild = Policy::parse("stay ::legacy::compat::*\n").unwrap();
    assert_eq!(
        wild.entries,
        vec![PolicyEntry { kind: PolicyKind::Stay, target: "legacy::compat::*".to_owned() }]
    );
    let e = Policy::parse("stay legacy::compat::*\nstay ::legacy::compat::*\n").unwrap_err();
    assert_eq!(e.line, 2);
    assert!(e.message.contains("duplicate"), "{e}");
    // Unsupported wildcards give a precise error; pointers inside signatures stay allowed.
    let e = Policy::parse("stay legacy::Foo*\n").unwrap_err();
    assert_eq!(e.line, 1);
    assert!(e.message.contains("wildcard"), "{e}");
    let e = Policy::parse("moves legacy::compat::*\n").unwrap_err();
    assert_eq!(e.line, 1);
    assert!(e.message.contains("wildcard"), "{e}");
    assert!(Policy::parse("stay legacy::f(const legacy::Mine *)\n").is_ok());

    // SF6: signature normalisation.
    assert_eq!(
        normalise_signature("legacy::hash_value(const legacy::Mine &)"),
        normalise_signature("legacy::hash_value(const legacy::Mine&)")
    );
    assert_eq!(
        normalise_signature("legacy::f( int , const  legacy::Mine * const )"),
        normalise_signature("legacy::f(int, const legacy::Mine*const)")
    );
    assert_eq!(
        normalise_signature("legacy::operator <<(Foo<Bar<int> > &)"),
        normalise_signature("legacy::operator<<(Foo<Bar<int>>&)")
    );
    assert_eq!(
        normalise_signature("legacy::operator  new(unsigned  long)"),
        "legacy::operator new(unsigned long)"
    );
}

// ---------------------------------------------------------------------------
// FactBlob and built-in fact kinds 1..=5 + future extensibility (spec/migrate.md §2)

#[test]
fn fact_blob_round_trip_and_unknown_future_kind_admitted() {
    let own = OwnershipFact {
        entities: vec![
            OwnershipEntry {
                key: d(1),
                kind: KeyKind::Class,
                dependency: false,
                name: "legacy::A".to_owned(),
                namespace_path: vec![b"legacy".to_vec()],
            },
            OwnershipEntry {
                key: d(2),
                kind: KeyKind::Function,
                dependency: true,
                name: "legacy::f()".to_owned(),
                namespace_path: vec![b"legacy".to_vec()],
            },
        ],
        local: vec![OwnershipEntry {
            key: d(7),
            kind: KeyKind::Function,
            dependency: false,
            name: "legacy::local_helper()".to_owned(),
            namespace_path: vec![b"legacy".to_vec()],
        }],
    };
    let def = DefinedFact {
        defined: vec![d(1)],
        declared_only: vec![d(2)],
        declared_only_members: vec![DeclaredOnlyMember {
            member: d(6),
            unit: d(1),
            is_virtual: true,
        }],
    };
    let used = UsedDeclaredOnlyFact { used: vec![d(6)], incomplete: false };
    let mem = MembersFact {
        outside: Vec::new(),
        openings: vec![NamespaceOpening {
            namespace_path: vec![b"legacy".to_vec()],
            is_inline: false,
            open_offset: 0,
            body_lo: 18,
            body_hi: 60,
            close_offset: 61,
            members: vec![
                MemberUnit { lo: 20, hi: 35, key: d(1) },
                MemberUnit { lo: 40, hi: 55, key: d(2) },
            ],
            barriers: vec![MemberBarrier { lo: 36, hi: 39, kind: BarrierKind::Directive }],
            has_skipped_group: true,
            in_included_root: false,
        }],
    };
    let pri = PrimariesFact { links: vec![PrimaryLink { dependent: d(3), primary: d(1) }] };
    let ex = ExistingFact {
        program_wide: vec![ExistingEntry {
            key: d(4),
            kind: KeyKind::Class,
            name: "acme::Res".to_owned(),
        }],
        local: vec![ExistingEntry {
            key: d(5),
            kind: KeyKind::Function,
            name: "acme::helper()".to_owned(),
        }],
    };
    // Future fact kind 8 (e.g. from M4-F3 / M4-F5) MUST be admitted without bumping FACT_BLOB_FORMAT
    // (kind 7 is WP-197's `only_by_inclusion`).
    let future = FactRow { kind: 8, payload: b"future-fact-payload".to_vec() };

    let blob = FactBlob::new(
        b"/src/a.h".to_vec(),
        vec![
            own.into_row(),
            def.into_row(),
            mem.into_row(),
            pri.into_row(),
            ex.into_row(),
            used.into_row(),
            future.clone(),
        ],
    );
    assert_eq!(blob.format, FACT_BLOB_FORMAT);
    let bytes = blob.to_bytes();
    let back = FactBlob::from_bytes(&bytes).unwrap();
    assert_eq!(back, blob);
    assert_eq!(back.content_id(), content_digest(&bytes));
    assert_eq!(OwnershipFact::from_bytes(back.row(FACT_KIND_OWNERSHIP).unwrap()).unwrap(), own);
    assert_eq!(DefinedFact::from_bytes(back.row(FACT_KIND_DEFINED).unwrap()).unwrap(), def);
    assert_eq!(MembersFact::from_bytes(back.row(FACT_KIND_MEMBERS).unwrap()).unwrap(), mem);
    assert_eq!(PrimariesFact::from_bytes(back.row(FACT_KIND_PRIMARIES).unwrap()).unwrap(), pri);
    assert_eq!(ExistingFact::from_bytes(back.row(FACT_KIND_EXISTING).unwrap()).unwrap(), ex);
    assert_eq!(
        UsedDeclaredOnlyFact::from_bytes(back.row(FACT_KIND_USED_DECLARED_ONLY).unwrap()).unwrap(),
        used
    );
    assert_eq!(back.row(8), Some(future.payload.as_slice()));
}

#[allow(clippy::too_many_lines, reason = "one guard per reader rule, listed together")]
/// WP-197 (D0): fact kind 7 round-trips, and its keys must be dependency entries of
/// the same blob's kind 1 row, in the same list.
#[test]
fn only_by_inclusion_fact_round_trip_and_guards() {
    let entry = |k: u8, dependency: bool| OwnershipEntry {
        key: d(k),
        kind: KeyKind::Class,
        dependency,
        name: format!("legacy::C{k}"),
        namespace_path: vec![b"legacy".to_vec()],
    };
    let own = OwnershipFact {
        entities: vec![entry(1, true), entry(2, false)],
        local: vec![entry(3, true)],
    };
    let obi = OnlyByInclusionFact { entities: vec![d(1)], local: vec![d(3)] };
    assert_eq!(obi.into_row().kind, FACT_KIND_ONLY_BY_INCLUSION);
    assert_eq!(OnlyByInclusionFact::from_bytes(&obi.to_bytes()).unwrap(), obi);
    let blob = FactBlob::new(b"/src/own2.h".to_vec(), vec![own.into_row(), obi.into_row()]);
    assert!(blob.validate().is_ok());
    let back = FactBlob::from_bytes(&blob.to_bytes()).unwrap();
    assert_eq!(back, blob);

    // Payload guards.
    assert!(OnlyByInclusionFact { entities: vec![], local: vec![] }.validate().is_err());
    assert!(OnlyByInclusionFact { entities: vec![d(2), d(1)], local: vec![] }.validate().is_err());
    let mut e = Encoder::new();
    e.count(0).count(0);
    assert_eq!(
        OnlyByInclusionFact::from_bytes(&e.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );
    let mut e = Encoder::new();
    e.count(2).digest(&d(2)).digest(&d(1)).count(0);
    assert_eq!(
        OnlyByInclusionFact::from_bytes(&e.into_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );

    // Cross-row guards: an owned entry, a key of the other list, a missing key, no kind 1 row.
    let bad = |obi: OnlyByInclusionFact, with_own: bool| {
        let mut rows = Vec::new();
        if with_own {
            rows.push(own.into_row());
        }
        rows.push(obi.into_row());
        let blob = FactBlob { format: FACT_BLOB_FORMAT, file: b"/src/own2.h".to_vec(), rows };
        assert!(blob.validate().is_err(), "{blob:?}");
        let mut e = Encoder::new();
        e.uv(blob.format).bytes(&blob.file).count(blob.rows.len());
        for r in &blob.rows {
            e.uv(r.kind).bytes(&r.payload);
        }
        assert_eq!(FactBlob::from_bytes(&e.into_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    };
    bad(OnlyByInclusionFact { entities: vec![d(2)], local: vec![] }, true);
    bad(OnlyByInclusionFact { entities: vec![d(3)], local: vec![] }, true);
    bad(OnlyByInclusionFact { entities: vec![], local: vec![d(1)] }, true);
    bad(OnlyByInclusionFact { entities: vec![d(9)], local: vec![] }, true);
    bad(OnlyByInclusionFact { entities: vec![d(1)], local: vec![] }, false);
}

#[test]
fn fact_blob_and_payload_reader_guards() {
    // Unsupported format version.
    let mut e = Encoder::new();
    e.uv(2).bytes(b"/src/a.h").count(1).uv(7).bytes(b"x");
    assert_eq!(FactBlob::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::UnsupportedVersion);

    // Relative path rejected.
    let mut e = Encoder::new();
    e.uv(1).bytes(b"rel/a.h").count(1).uv(7).bytes(b"x");
    assert_eq!(FactBlob::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // Empty rows rejected.
    let mut e = Encoder::new();
    e.uv(1).bytes(b"/src/a.h").count(0);
    assert_eq!(FactBlob::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // Kind 0 rejected.
    let mut e = Encoder::new();
    e.uv(1).bytes(b"/src/a.h").count(1).uv(0).bytes(b"x");
    assert_eq!(FactBlob::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // Non-ascending rows rejected.
    let mut e = Encoder::new();
    e.uv(1).bytes(b"/src/a.h").count(2).uv(8).bytes(b"a").uv(7).bytes(b"b");
    assert_eq!(FactBlob::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // OwnershipFact: empty, unsorted, invalid bool, empty name, overlapping entities & local.
    let mut e = Encoder::new();
    e.count(0).count(0);
    assert_eq!(OwnershipFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    let mut e = Encoder::new();
    e.count(1).digest(&d(1)).uv(KeyKind::Class.code()).u8(2).str("a").count(0).count(0);
    assert_eq!(OwnershipFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    let mut e = Encoder::new();
    e.count(1).digest(&d(1)).uv(KeyKind::Class.code()).u8(0).str("").count(0).count(0);
    assert_eq!(OwnershipFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    let mut e = Encoder::new();
    e.count(1)
        .digest(&d(1))
        .uv(KeyKind::Class.code())
        .u8(0)
        .str("legacy::X")
        .count(0)
        .count(1)
        .digest(&d(1))
        .uv(KeyKind::Class.code())
        .u8(0)
        .str("legacy::X")
        .count(0);
    assert_eq!(OwnershipFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // DefinedFact: empty, overlapping defined/declared_only, self-unit member rejected.
    let mut e = Encoder::new();
    e.count(0).count(0).count(0);
    assert_eq!(DefinedFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    let mut e = Encoder::new();
    e.count(1).digest(&d(1)).count(1).digest(&d(1)).count(0);
    assert_eq!(DefinedFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    let mut e = Encoder::new();
    e.count(0).count(0).count(1).digest(&d(1)).digest(&d(1)).u8(0);
    assert_eq!(DefinedFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // UsedDeclaredOnlyFact: empty (incomplete=false), bad bool, unsorted rejected.
    let mut e = Encoder::new();
    e.u8(0).count(0);
    assert_eq!(
        UsedDeclaredOnlyFact::from_bytes(e.as_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );
    let mut e = Encoder::new();
    e.u8(2).count(0);
    assert_eq!(
        UsedDeclaredOnlyFact::from_bytes(e.as_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );
    let mut e = Encoder::new();
    e.u8(0).count(2).digest(&d(2)).digest(&d(1));
    assert_eq!(
        UsedDeclaredOnlyFact::from_bytes(e.as_bytes()).unwrap_err().kind,
        ErrorKind::Malformed
    );
    // Incomplete=true with empty `used` is valid!
    let inc_only = UsedDeclaredOnlyFact { used: Vec::new(), incomplete: true };
    assert_eq!(UsedDeclaredOnlyFact::from_bytes(&inc_only.to_bytes()).unwrap(), inc_only);

    // MembersFact: empty, out-of-order offsets, member outside body, unlisted BarrierKind.
    let mut e = Encoder::new();
    e.count(0).count(0);
    assert_eq!(MembersFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    // FR4 MF3: a fact holding only outside-opening units is valid; unsorted ones are not.
    let only_outside = MembersFact { openings: Vec::new(), outside: vec![d(1), d(2)] };
    assert_eq!(MembersFact::from_bytes(&only_outside.to_bytes()).unwrap(), only_outside);
    let mut e = Encoder::new();
    e.count(0).count(2).digest(&d(2)).digest(&d(1));
    assert_eq!(MembersFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    // FR4 MF1/MF2: two views of one opening (same offset, different path) are valid in
    // ascending view order; the same view twice is not.
    let view = |path: &[&[u8]], inc: u8, e: &mut Encoder| {
        e.count(path.len());
        for c in path {
            e.bytes(c);
        }
        e.u8(0).uv(0).uv(10).uv(20).uv(21).count(0).count(0).u8(0).u8(inc);
    };
    let mut e = Encoder::new();
    e.count(2);
    view(&[b"legacy"], 0, &mut e);
    view(&[b"other", b"legacy"], 1, &mut e);
    e.count(0);
    assert_eq!(MembersFact::from_bytes(e.as_bytes()).unwrap().openings.len(), 2);
    let mut e = Encoder::new();
    e.count(2);
    view(&[b"legacy"], 0, &mut e);
    view(&[b"legacy"], 0, &mut e);
    e.count(0);
    assert_eq!(MembersFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    let mut e = Encoder::new();
    e.count(1).count(1).bytes(b"legacy").u8(0).uv(10).uv(5).uv(20).uv(21).count(0).count(0).u8(0);
    assert_eq!(MembersFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    // FR6 MF-F1: `foreign_opening` (6) round-trips; the next code (7) is unlisted and the
    // reader fails closed on it.
    let with_barrier = |code: u64| {
        let mut e = Encoder::new();
        e.count(1).count(1).bytes(b"legacy").u8(0).uv(0).uv(10).uv(20).uv(21).count(0);
        e.count(1).uv(11).uv(15).uv(code).u8(0).u8(0).count(0);
        e
    };
    let ok = MembersFact::from_bytes(with_barrier(6).as_bytes()).unwrap();
    assert_eq!(
        ok.openings[0].barriers,
        vec![MemberBarrier { lo: 11, hi: 15, kind: BarrierKind::ForeignOpening }]
    );
    assert_eq!(MembersFact::from_bytes(&ok.to_bytes()).unwrap(), ok);
    assert_eq!(BarrierKind::ForeignOpening.code(), 6);
    let err = MembersFact::from_bytes(with_barrier(7).as_bytes()).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Malformed);

    // PrimariesFact: empty, self-loop, unsorted.
    let mut e = Encoder::new();
    e.count(0);
    assert_eq!(PrimariesFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    let mut e = Encoder::new();
    e.count(1).digest(&d(1)).digest(&d(1));
    assert_eq!(PrimariesFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // ExistingFact: empty, overlapping program_wide & local.
    let mut e = Encoder::new();
    e.count(0).count(0);
    assert_eq!(ExistingFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    let mut e = Encoder::new();
    e.count(1)
        .digest(&d(1))
        .uv(KeyKind::Class.code())
        .str("acme::X")
        .count(1)
        .digest(&d(1))
        .uv(KeyKind::Class.code())
        .str("acme::X");
    assert_eq!(ExistingFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
}

// ---------------------------------------------------------------------------
// Shard sections 40 (`facts`), 41 (`consulted`), and unassigned 35..=39

#[test]
fn shard_facts_and_consulted_round_trip_and_guards() {
    let mut s = base_map_shard();
    s.facts = Some(Facts { rule: rule(), pp_complete: true, blobs: vec![d(1), d(2)] });
    s.consulted = Some(Consulted { basis: d(9), keys: vec![d(3), d(4)] });
    let bytes = s.to_bytes();
    assert_eq!(Shard::from_bytes(&bytes).unwrap(), s);
    let text = dump(&bytes).unwrap();
    assert_eq!(undump(&json::parse(text.as_bytes()).unwrap()).unwrap(), bytes);
    assert_eq!(Shard::from_json(&s.to_json()).unwrap(), s);

    // Diagnosed shard may carry facts (e.g. pp_complete = false), but NOT consulted.
    let mut diag = base_map_shard();
    diag.outcome = Outcome {
        status: Status::Diagnosed,
        errors: 1,
        warnings: 0,
        message: "pp error".to_owned(),
    };
    diag.facts = Some(Facts { rule: rule(), pp_complete: false, blobs: Vec::new() });
    assert_eq!(Shard::from_bytes(&diag.to_bytes()).unwrap(), diag);

    let mut bad_diag_consult = diag.clone();
    bad_diag_consult.consulted = Some(Consulted { basis: d(9), keys: Vec::new() });
    assert!(bad_diag_consult.validate().unwrap_err().contains("status is not ok"));

    // Verify phase may not carry facts or consulted.
    let mut bad_phase = base_map_shard();
    bad_phase.phase = Phase::Verify;
    bad_phase.facts = Some(Facts { rule: rule(), pp_complete: true, blobs: Vec::new() });
    assert!(bad_phase.validate().unwrap_err().contains("phase is not map"));

    // Unsorted blobs / consulted keys rejected.
    let mut bad_blobs = base_map_shard();
    bad_blobs.facts = Some(Facts { rule: rule(), pp_complete: true, blobs: vec![d(2), d(1)] });
    assert!(bad_blobs.validate().unwrap_err().contains("sections.facts.blobs[1]"));

    let mut bad_keys = base_map_shard();
    bad_keys.consulted = Some(Consulted { basis: d(9), keys: vec![d(5), d(5)] });
    assert!(bad_keys.validate().unwrap_err().contains("sections.consulted.keys[1]"));

    // Equal from/to rejected.
    let mut bad_rule = base_map_shard();
    bad_rule.facts = Some(Facts {
        rule: MigrateRule { from: vec![b"same".to_vec()], to: vec![b"same".to_vec()] },
        pp_complete: true,
        blobs: Vec::new(),
    });
    assert!(bad_rule.validate().unwrap_err().contains("sections.facts.rule"));

    // Unassigned section IDs 30 and 39 MUST remain UnknownSection (36 and 37 are
    // WP-154's `token_use` and `watched_rows`, 38 is WP-174's `insertions`, and
    // 40 and 41 are WP-175's `facts` and `consulted`).
    for id in [30u64, 39u64] {
        let mut w = Writer::new(Shard::KIND, Shard::VERSION);
        let mut hdr = Encoder::new();
        hdr.digest(&d(1)).uv(1).uv(0);
        let mut out = Encoder::new();
        out.uv(0).uv(0).uv(0).str("");
        let mut cnt = Encoder::new();
        cnt.count(0);
        w.section(1, hdr.as_bytes());
        w.section(2, out.as_bytes());
        w.section(4, cnt.as_bytes());
        w.section(id, b"");
        let raw = w.finish();
        assert_eq!(
            Shard::from_bytes(&raw).unwrap_err().kind,
            ErrorKind::UnknownSection,
            "section id {id} must remain UnknownSection"
        );
    }
}

// ---------------------------------------------------------------------------
// BasisRoot (`BASI` v1) and all 4 basis parts (spec/migrate.md §5)

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "round-trip, root_digest sensitivity and reader guards for BasisRoot and parts"
)]
fn basis_root_and_parts_round_trip_and_guards() {
    let local_k = local_unit_key(&d(7), b"/src/a.h");
    let mut stay_entries = vec![
        StayEntry { key: d(1), reasons: vec![StayReason::S1Dependency] },
        StayEntry { key: d(2), reasons: vec![StayReason::S3Policy, StayReason::S7Primary] },
        StayEntry { key: local_k, reasons: vec![StayReason::S3Policy] },
    ];
    stay_entries.sort_by_key(|e| e.key);
    let stay = StaySetPart {
        entries: stay_entries,
        kept: vec![d(2)],
        local_kept: vec![LocalResident { key: d(7), file: b"/src/a.h".to_vec() }],
    };
    assert_eq!(StaySetPart::from_bytes(&stay.to_bytes()).unwrap(), stay);
    assert!(stay.contains_local(&d(7), b"/src/a.h"));
    assert!(!stay.contains_local(&d(7), b"/src/b.h"));

    let res = ResidentsPart {
        existing: vec![d(10), d(11)],
        existing_local: vec![LocalResident { key: d(12), file: b"/src/a.cc".to_vec() }],
    };
    assert_eq!(ResidentsPart::from_bytes(&res.to_bytes()).unwrap(), res);

    let pins = PinsPart { pins: vec![d(20), d(21)] };
    assert_eq!(PinsPart::from_bytes(&pins.to_bytes()).unwrap(), pins);

    let fp = FileBasisPart {
        file: b"/src/a.h".to_vec(),
        blocks: vec![
            BlockDecision {
                open_offset: 0,
                body_lo: 18,
                body_hi: 40,
                close_offset: 41,
                disposition: BlockDisposition::AllMovers,
                runs: Vec::new(),
                refusals: Vec::new(),
            },
            BlockDecision {
                open_offset: 50,
                body_lo: 68,
                body_hi: 120,
                close_offset: 121,
                disposition: BlockDisposition::Mixed,
                runs: vec![StayerRun { lo: 70, hi: 95, keys: vec![d(1), d(2)] }],
                refusals: vec![BlockRefusal {
                    lo: 96,
                    hi: 115,
                    kind: BlockRefusalKind::IncludeSplit,
                    pins: vec![d(3)],
                }],
            },
        ],
        extensions: vec![FactRow { kind: 9, payload: b"ext".to_vec() }],
    };
    assert_eq!(FileBasisPart::from_bytes(&fp.to_bytes()).unwrap(), fp);

    let root = BasisRoot {
        rule: rule(),
        policy: Policy::parse("stay legacy::B\n").unwrap(),
        observers: vec![d(0x10), d(0x20)],
        stay_set: stay.content_id(),
        residents: res.content_id(),
        pins: pins.content_id(),
        files: vec![BasisFilePartRef { file: b"/src/a.h".to_vec(), part: fp.content_id() }],
        extensions: vec![FactRow { kind: 7, payload: b"root-ext".to_vec() }],
    };
    let bytes = root.to_bytes();
    assert_eq!(BasisRoot::from_bytes(&bytes).unwrap(), root);
    assert_eq!(BasisRoot::from_json(&root.to_json()).unwrap(), root);
    let text = dump(&bytes).unwrap();
    assert_eq!(undump(&json::parse(text.as_bytes()).unwrap()).unwrap(), bytes);
    assert_eq!(content_id(&bytes).unwrap().as_bytes()[..], bytes[bytes.len() - TRAILER_LEN..]);

    // SF4 + M12: changing ANY field of BasisRoot (including `extensions`) changes `root_digest()`.
    let base_digest = root.root_digest();
    let mut r_ext = root.clone();
    r_ext.extensions[0].payload = b"changed".to_vec();
    assert_ne!(r_ext.root_digest(), base_digest);
    let mut r_no_ext = root.clone();
    r_no_ext.extensions.clear();
    assert_ne!(r_no_ext.root_digest(), base_digest);
    let mut r_pins = root.clone();
    r_pins.pins = d(0xFF);
    assert_ne!(r_pins.root_digest(), base_digest);
    let mut r_res = root.clone();
    r_res.residents = d(0xFE);
    assert_ne!(r_res.root_digest(), base_digest);
    let mut r_stay = root.clone();
    r_stay.stay_set = d(0xFD);
    assert_ne!(r_stay.root_digest(), base_digest);
    let mut r_obs = root.clone();
    r_obs.observers.push(d(0x30));
    assert_ne!(r_obs.root_digest(), base_digest);
    let mut r_pol = root.clone();
    r_pol.policy = Policy::empty();
    assert_ne!(r_pol.root_digest(), base_digest);
    let mut r_rule = root.clone();
    r_rule.rule = MigrateRule::parse("legacy", "other").unwrap();
    assert_ne!(r_rule.root_digest(), base_digest);

    // Reader guards on BasisRoot.
    let mut bad_obs = root.clone();
    bad_obs.observers = vec![d(0x20), d(0x10)];
    assert!(bad_obs.validate().unwrap_err().contains("sections.basis.observers[1]"));

    let mut bad_files = root.clone();
    bad_files.files = vec![BasisFilePartRef { file: b"rel.h".to_vec(), part: d(1) }];
    assert!(bad_files.validate().unwrap_err().contains("sections.basis.files[0]"));

    let mut bad_ext_zero = root.clone();
    bad_ext_zero.extensions = vec![FactRow { kind: 0, payload: b"x".to_vec() }];
    assert!(bad_ext_zero.validate().unwrap_err().contains("sections.basis.extensions[0]"));

    let mut bad_ext_order = root.clone();
    bad_ext_order.extensions = vec![
        FactRow { kind: 8, payload: b"a".to_vec() },
        FactRow { kind: 7, payload: b"b".to_vec() },
    ];
    assert!(bad_ext_order.validate().unwrap_err().contains("sections.basis.extensions[1]"));

    // Reader guards on StaySetPart (kept / local_kept not in entries; empty reasons; unsupported format).
    let mut e = Encoder::new();
    e.uv(BASIS_PART_FORMAT).count(0).count(1).digest(&d(9)).count(0);
    assert_eq!(StaySetPart::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    let mut e = Encoder::new();
    e.uv(BASIS_PART_FORMAT).count(0).count(0).count(1).digest(&d(9)).bytes(b"/src/a.h");
    assert_eq!(StaySetPart::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    let mut e = Encoder::new();
    e.uv(99).count(0).count(0).count(0);
    assert_eq!(
        StaySetPart::from_bytes(e.as_bytes()).unwrap_err().kind,
        ErrorKind::UnsupportedVersion
    );

    // Reader guards on FileBasisPart (non-Mixed carrying runs; empty part; overlapping runs).
    let mut e = Encoder::new();
    e.uv(BASIS_PART_FORMAT)
        .bytes(b"/src/a.h")
        .count(1)
        .uv(0)
        .uv(10)
        .uv(50)
        .uv(51)
        .uv(BlockDisposition::AllMovers.code())
        .count(1)
        .uv(12)
        .uv(20)
        .count(1)
        .digest(&d(1))
        .count(0);
    assert_eq!(FileBasisPart::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    let mut e = Encoder::new();
    e.uv(BASIS_PART_FORMAT).bytes(b"/src/a.h").count(0).count(0);
    assert_eq!(FileBasisPart::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
}

// ---------------------------------------------------------------------------
// BasisLookup lazy loading + positive/negative consulted recording

struct CountingLoader<'a> {
    parts: &'a BTreeMap<Digest, Vec<u8>>,
    loaded: std::cell::RefCell<Vec<Digest>>,
}
impl BasisPartLoader for CountingLoader<'_> {
    fn load_part(&self, digest: &Digest) -> Result<Vec<u8>, String> {
        self.loaded.borrow_mut().push(*digest);
        self.parts.load_part(digest)
    }
}

#[test]
fn basis_lookup_records_negative_and_loads_only_queried_files() {
    let stay = StaySetPart {
        entries: vec![StayEntry { key: d(1), reasons: vec![StayReason::S1Dependency] }],
        kept: Vec::new(),
        local_kept: Vec::new(),
    };
    let res = ResidentsPart {
        existing: vec![d(10)],
        existing_local: vec![LocalResident { key: d(11), file: b"/src/a.h".to_vec() }],
    };
    let pins = PinsPart { pins: vec![d(20)] };
    let fp_a = FileBasisPart {
        file: b"/src/a.h".to_vec(),
        blocks: vec![BlockDecision {
            open_offset: 0,
            body_lo: 18,
            body_hi: 40,
            close_offset: 41,
            disposition: BlockDisposition::AllMovers,
            runs: Vec::new(),
            refusals: Vec::new(),
        }],
        extensions: vec![FactRow { kind: 7, payload: b"ok".to_vec() }],
    };
    let fp_b = FileBasisPart {
        file: b"/src/b.h".to_vec(),
        blocks: vec![BlockDecision {
            open_offset: 0,
            body_lo: 18,
            body_hi: 40,
            close_offset: 41,
            disposition: BlockDisposition::AllStayers,
            runs: Vec::new(),
            refusals: Vec::new(),
        }],
        extensions: Vec::new(),
    };

    let mut parts: BTreeMap<Digest, Vec<u8>> = BTreeMap::new();
    for b in [stay.to_bytes(), res.to_bytes(), pins.to_bytes(), fp_a.to_bytes(), fp_b.to_bytes()] {
        parts.insert(content_digest(&b), b);
    }
    let root = BasisRoot {
        rule: rule(),
        policy: Policy::empty(),
        observers: vec![d(0x11)],
        stay_set: stay.content_id(),
        residents: res.content_id(),
        pins: pins.content_id(),
        files: vec![
            BasisFilePartRef { file: b"/src/a.h".to_vec(), part: fp_a.content_id() },
            BasisFilePartRef { file: b"/src/b.h".to_vec(), part: fp_b.content_id() },
        ],
        extensions: vec![FactRow { kind: 11, payload: b"root_ok".to_vec() }],
    };

    let loader = CountingLoader { parts: &parts, loaded: std::cell::RefCell::new(Vec::new()) };
    let mut lookup = BasisLookup::new(&root, &loader);

    // Positive + negative lookups across all domains.
    assert!(lookup.is_stay(&d(1)).unwrap());
    assert!(!lookup.is_stay(&d(99)).unwrap());
    assert!(lookup.is_resident(&d(10)).unwrap());
    assert!(!lookup.is_resident(&d(98)).unwrap());
    assert!(lookup.is_local_resident(&d(11), b"/src/a.h").unwrap());
    assert!(!lookup.is_local_resident(&d(11), b"/src/other.h").unwrap());
    assert!(lookup.is_pinned(&d(20)).unwrap());
    assert!(!lookup.is_pinned(&d(97)).unwrap());
    assert!(lookup.block_decision(b"/src/a.h", 0).unwrap().is_some());
    assert!(lookup.block_decision(b"/src/a.h", 999).unwrap().is_none());
    assert_eq!(lookup.file_extension(b"/src/a.h", 7).unwrap().as_deref(), Some(b"ok".as_slice()));
    assert!(lookup.file_extension(b"/src/a.h", 8).unwrap().is_none());
    assert_eq!(lookup.root_extension(11), Some(b"root_ok".as_slice()));
    assert!(lookup.root_extension(12).is_none());

    // Only `/src/a.h` was loaded — `/src/b.h` was NEVER touched!
    assert_eq!(lookup.loaded_files(), vec![b"/src/a.h".as_slice()]);
    assert!(!loader.loaded.borrow().contains(&fp_b.content_id()));

    let consulted = lookup.into_consulted();
    assert_eq!(consulted.basis, root.root_digest());
    for expected in [
        consult_stay_key(&d(1)),
        consult_stay_key(&d(99)),
        consult_resident_key(&d(10)),
        consult_resident_key(&d(98)),
        consult_resident_local_key(&d(11), b"/src/a.h"),
        consult_resident_local_key(&d(11), b"/src/other.h"),
        consult_pin_key(&d(20)),
        consult_pin_key(&d(97)),
        consult_block_key(b"/src/a.h", 0),
        consult_block_key(b"/src/a.h", 999),
        consult_file_ext_key(b"/src/a.h", 7),
        consult_file_ext_key(b"/src/a.h", 8),
        consult_root_ext_key(11),
        consult_root_ext_key(12),
    ] {
        assert!(
            consulted.keys.binary_search(&expected).is_ok(),
            "missing consulted key {expected}"
        );
    }
}
