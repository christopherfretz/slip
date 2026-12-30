//! Reader guards and round trips for namespace migration formats
//! (`spec/migrate.md`, `spec/model.md` §5.1 & §8; work package WP-175).

use std::collections::BTreeMap;

use slip_model::container::{TRAILER_LEN, Writer};
use slip_model::designator::{Designator, DesignatorHow, Index as DesignatorIndex, ScopeSeg};
use slip_model::formats::{content_id, dump, undump};
use slip_model::hash::content_digest;
use slip_model::json;
use slip_model::keys::{KeyKind, Name};
use slip_model::migrate::{
    BASIS_PART_FORMAT, BarrierKind, BasisFilePartRef, BasisLookup, BasisPartLoader, BasisRoot,
    BlockDecision, BlockDisposition, BlockRefusal, BlockRefusalKind, Consulted, DeclaredOnlyMember,
    DefinedFact, DestinationDecl, DestinationExtension, DestinationFact, DestinationKind,
    DestinationOpening, DestinationPrefix, ExistingEntry, ExistingFact, FACT_BLOB_FORMAT,
    FACT_KIND_DEFINED, FACT_KIND_DESTINATION, FACT_KIND_EXISTING, FACT_KIND_LOOKUP_HOLDS,
    FACT_KIND_MEMBERS, FACT_KIND_ORDINARY_LOOKUP, FACT_KIND_OWNERSHIP, FACT_KIND_PHYSICAL_FRIENDS,
    FACT_KIND_PRIMARIES, FACT_KIND_READING, FACT_KIND_USED_DECLARED_ONLY, FactBlob, FactRow, Facts,
    FileBasisPart, HoldClass, HoldRoute, HoldRow, LocalResident, LookupHoldsFact, MemberBarrier,
    MemberPlacement, MemberUnit, MembersFact, MigrateRule, NamespaceOpening, OdrUsed, OdrUsesFact,
    OpeningRole, OwnershipEntry, OwnershipFact, PinsPart, Policy, PolicyEntry, PolicyKind,
    PrimariesFact, PrimaryLink, ReadInstance, ReadingFact, RenameKind, ResidentsPart, RoleGap,
    RouteKind, StayEntry, StayReason, StaySetPart, StayerRun, Steps, UnitRef, UnkeyedUnit,
    UnnamedUnit, UsedDeclaredOnlyFact, consult_block_key, consult_file_ext_key, consult_pin_key,
    consult_resident_key, consult_resident_local_key, consult_root_ext_key, consult_stay_key,
    local_unit_key, normalise_signature, policy_name,
};
use slip_model::unit_ref::{self, Resolution};
use slip_model::wire::{Decoder, Encoder, ErrorKind};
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
    // A `*` is a wildcard only as a trailing `::*` (WP-193 fix round 5, SF-K1): any
    // other `*` is part of a name Slip displays, written back as a `stay`.
    for target in [
        "legacy::Foo*",
        "legacy::operator*",
        "legacy::operator*=",
        "legacy::operator->*",
        "legacy::P<type-parameter-0-0 *>",
        "legacy::P<int legacy::Q::*>",
        "legacy::V<const char *>",
    ] {
        let p = Policy::parse(&format!("stay {target}\nmoves ::{target}\n")).unwrap();
        assert_eq!(
            p.entries,
            vec![
                PolicyEntry { kind: PolicyKind::Stay, target: target.to_owned() },
                PolicyEntry { kind: PolicyKind::Moves, target: target.to_owned() },
            ],
            "{target}"
        );
        assert!(p.validate().is_ok(), "{target}");
    }
    let e = Policy::parse("stay legacy::Foo<int>::*\n").unwrap_err();
    assert_eq!(e.line, 1);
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
#[allow(clippy::too_many_lines, reason = "one blob holding every fact kind, round-tripped")]
fn fact_blob_round_trip_and_unknown_future_kind_admitted() {
    let own = OwnershipFact {
        entities: vec![
            OwnershipEntry {
                key: d(1),
                kind: KeyKind::Class,
                dependency: false,
                rebuilt_opening: false,
                is_unit: true,
                unit: None,
                designator: Some(Designator {
                    scope: vec![ScopeSeg::named(b"legacy".to_vec(), false)],
                    name: Name::Identifier(b"A".to_vec()),
                    spelling: b"A".to_vec(),
                    how: DesignatorHow::Declared,
                }),
                designator_known: true,
                name: "legacy::A".to_owned(),
                namespace_path: vec![b"legacy".to_vec()],
            },
            OwnershipEntry {
                key: d(2),
                kind: KeyKind::Function,
                dependency: true,
                rebuilt_opening: false,
                is_unit: true,
                unit: None,
                designator: Some(Designator {
                    scope: vec![ScopeSeg::named(b"legacy".to_vec(), false)],
                    name: Name::Identifier(b"f".to_vec()),
                    spelling: b"f".to_vec(),
                    how: DesignatorHow::Declared,
                }),
                designator_known: true,
                name: "legacy::f()".to_owned(),
                namespace_path: vec![b"legacy".to_vec()],
            },
            // SF-I2 (WP-175 FR9): no unit of its own, its unit recorded.
            OwnershipEntry {
                key: d(3),
                kind: KeyKind::Variable,
                dependency: false,
                rebuilt_opening: false,
                is_unit: false,
                unit: Some(d(1)),
                designator: None,
                designator_known: true,
                name: "legacy::au".to_owned(),
                namespace_path: vec![b"legacy".to_vec()],
            },
        ],
        local: vec![OwnershipEntry {
            key: d(7),
            kind: KeyKind::Function,
            dependency: false,
            rebuilt_opening: false,
            is_unit: true,
            unit: None,
            designator: Some(Designator {
                scope: vec![ScopeSeg::named(b"legacy".to_vec(), false)],
                name: Name::Identifier(b"local_helper".to_vec()),
                spelling: b"local_helper".to_vec(),
                how: DesignatorHow::Declared,
            }),
            designator_known: true,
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
            name: "legacy::C::m".to_owned(),
        }],
    };
    let used = UsedDeclaredOnlyFact { used: vec![d(6)], incomplete: false };
    let mem = MembersFact {
        outside: Vec::new(),
        openings: vec![NamespaceOpening {
            macro_placements: vec![
                MemberPlacement { lo: 20, hi: 35, paste_before: true, paste_after: false },
                MemberPlacement { lo: 40, hi: 55, paste_before: true, paste_after: true },
            ],
            namespace_path: vec![b"legacy".to_vec()],
            is_inline: false,
            owned_macro: true,
            open_offset: 0,
            body_lo: 18,
            body_hi: 60,
            close_offset: 61,
            name: None,
            members: vec![
                MemberUnit { lo: 20, hi: 35, key: d(1) },
                MemberUnit { lo: 40, hi: 55, key: d(2) },
            ],
            barriers: vec![MemberBarrier { lo: 36, hi: 39, kind: BarrierKind::Directive }],
            has_skipped_group: true,
            in_included_root: false,
            unkeyed: Vec::new(),
            unnamed: Vec::new(),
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
    let mut holds_rows = vec![
        HoldRow {
            class: HoldClass::HOp,
            site: 120,
            holder: None,
            routes: vec![HoldRoute {
                found: UnitRef::Keyed(d(2)),
                kind: RouteKind::AdlNs { bringers: vec![UnitRef::Keyed(d(1)), UnitRef::Fixed] },
            }],
        },
        HoldRow {
            class: HoldClass::HDep,
            site: 240,
            holder: Some(UnitRef::Keyed(d(3))),
            routes: vec![
                HoldRoute {
                    found: UnitRef::Pinned,
                    kind: RouteKind::AdlNs { bringers: vec![UnitRef::Keyed(d(1))] },
                },
                HoldRoute { found: UnitRef::Keyed(d(2)), kind: RouteKind::OrdNs },
                HoldRoute {
                    found: UnitRef::Keyed(d(2)),
                    kind: RouteKind::OrdUdir { directives: vec![UnitRef::Fixed] },
                },
            ],
        },
    ];
    holds_rows.sort_by(|a, b| (&a.routes, &a.holder).cmp(&(&b.routes, &b.holder)));
    let holds = LookupHoldsFact { rows: holds_rows };
    // Future fact kind 8 (e.g. from M4-F3 / M4-F5) MUST be admitted without bumping FACT_BLOB_FORMAT.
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
            holds.into_row(),
            future.clone(),
            pri.into_physical_friends_row(),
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
    assert_eq!(back.row(FACT_KIND_PHYSICAL_FRIENDS), back.row(FACT_KIND_PRIMARIES));
    assert_eq!(ExistingFact::from_bytes(back.row(FACT_KIND_EXISTING).unwrap()).unwrap(), ex);
    assert_eq!(
        UsedDeclaredOnlyFact::from_bytes(back.row(FACT_KIND_USED_DECLARED_ONLY).unwrap()).unwrap(),
        used
    );
    assert_eq!(
        LookupHoldsFact::from_bytes(back.row(FACT_KIND_LOOKUP_HOLDS).unwrap()).unwrap(),
        holds
    );
    assert_eq!(back.row(8), Some(future.payload.as_slice()));
}

#[allow(clippy::too_many_lines, reason = "one guard per reader rule, listed together")]
#[test]
fn fact_blob_and_payload_reader_guards() {
    // Unsupported format version.
    let mut e = Encoder::new();
    e.uv(2).bytes(b"/src/a.h").count(1).uv(8).bytes(b"x");
    assert_eq!(FactBlob::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::UnsupportedVersion);

    // Relative path rejected.
    let mut e = Encoder::new();
    e.uv(1).bytes(b"rel/a.h").count(1).uv(8).bytes(b"x");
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
    e.uv(1).bytes(b"/src/a.h").count(2).uv(9).bytes(b"a").uv(8).bytes(b"b");
    assert_eq!(FactBlob::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // The physical-friend annotation uses the same validated wire payload as primaries.
    let mut e = Encoder::new();
    e.uv(1).bytes(b"/src/a.h").count(1).uv(FACT_KIND_PHYSICAL_FRIENDS).bytes(&[0]);
    assert_eq!(FactBlob::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // OwnershipFact: empty, unsorted, invalid bool, empty name, overlapping entities & local.
    let mut e = Encoder::new();
    e.count(0).count(0);
    assert_eq!(OwnershipFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    // The flags byte (WP-175 FR7): bit 0 `dependency`, bit 1 set when not `is_unit`; a
    // higher bit is malformed, and a byte of 0 or 1 (written before the bit) reads as a unit.
    let mut e = Encoder::new();
    e.count(1).digest(&d(1)).uv(KeyKind::Class.code()).u8(4).str("a").count(0).count(0);
    assert_eq!(OwnershipFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    for (byte, dependency, is_unit) in
        [(0u8, false, true), (1, true, true), (2, false, false), (3, true, false)]
    {
        let mut e = Encoder::new();
        e.count(1).digest(&d(1)).uv(KeyKind::Class.code()).u8(byte).str("a").count(0).count(0);
        let f = OwnershipFact::from_bytes(e.as_bytes()).unwrap();
        assert_eq!((f.entities[0].dependency, f.entities[0].is_unit), (dependency, is_unit));
        assert_eq!(f.to_bytes(), e.as_bytes(), "flags byte {byte} round-trips");
    }
    // Bit 2 (WP-175 FR9, SF-I2): a unit digest follows the byte; only with bit 1 (an
    // entity that is no unit of its own); bits 3 & 4 are `has_designator` / `no_designator`
    // (224r §1.1, mutually exclusive); bits 5..7 are malformed.
    for byte in [6u8, 7] {
        let mut e = Encoder::new();
        e.count(1).digest(&d(1)).uv(KeyKind::Class.code()).u8(byte).digest(&d(9));
        e.str("a").count(0).count(0);
        let f = OwnershipFact::from_bytes(e.as_bytes()).unwrap();
        assert_eq!((f.entities[0].is_unit, f.entities[0].unit), (false, Some(d(9))), "{byte}");
        assert_eq!(f.entities[0].dependency, byte == 7);
        assert!(!f.entities[0].designator_known, "neither bit 3 nor bit 4 => old blob");
        assert_eq!(f.to_bytes(), e.as_bytes(), "flags byte {byte} round-trips");
    }
    for byte in [5u8, 24, 30, 33, 64] {
        let mut e = Encoder::new();
        e.count(1).digest(&d(1)).uv(KeyKind::Class.code()).u8(byte).digest(&d(9));
        e.str("a").count(0).count(0);
        assert_eq!(
            OwnershipFact::from_bytes(e.as_bytes()).unwrap_err().kind,
            ErrorKind::Malformed,
            "{byte}"
        );
    }
    let bad = OwnershipFact {
        entities: vec![OwnershipEntry {
            key: d(1),
            kind: KeyKind::Class,
            dependency: false,
            rebuilt_opening: false,
            is_unit: true,
            unit: Some(d(2)),
            designator: None,
            designator_known: true,
            name: "a".to_owned(),
            namespace_path: Vec::new(),
        }],
        local: Vec::new(),
    };
    assert!(bad.validate().is_err());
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
    e.count(0).count(0).count(1).digest(&d(1)).digest(&d(1)).u8(0).str("legacy::X");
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
    // The opening's flags byte (WP-175 FR9, N3): bit 0 `is_inline`, bit 1 `owned_macro`
    // (a blob written before the bit reads `false`); a higher bit is malformed.
    let one = |is_inline: bool, owned_macro: bool| MembersFact {
        openings: vec![NamespaceOpening {
            macro_placements: Vec::new(),
            namespace_path: vec![b"legacy".to_vec()],
            is_inline,
            owned_macro,
            open_offset: 0,
            body_lo: 1,
            body_hi: 8,
            close_offset: 9,
            name: None,
            members: vec![MemberUnit { lo: 2, hi: 7, key: d(1) }],
            barriers: Vec::new(),
            has_skipped_group: false,
            in_included_root: false,
            unkeyed: Vec::new(),
            unnamed: Vec::new(),
        }],
        outside: Vec::new(),
    };
    let mut prefix = Encoder::new();
    prefix.count(1).count(1).bytes(b"legacy");
    let at = prefix.as_bytes().len();
    for (byte, is_inline, owned_macro) in
        [(0u8, false, false), (1, true, false), (2, false, true), (3, true, true)]
    {
        let bytes = one(is_inline, owned_macro).to_bytes();
        assert_eq!(bytes[at], byte);
        assert_eq!(MembersFact::from_bytes(&bytes).unwrap(), one(is_inline, owned_macro));
    }
    let mut bytes = one(false, false).to_bytes();
    bytes[at] = 4;
    assert_eq!(MembersFact::from_bytes(&bytes).unwrap_err().kind, ErrorKind::Malformed);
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
        e.u8(0).uv(0).uv(10).uv(20).uv(21).count(0).count(0).u8(0).u8(inc).count(0);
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
    // The last original barrier and the three certified envelopes round-trip.
    let with_barrier = |code: u64| {
        let mut e = Encoder::new();
        e.count(1).count(1).bytes(b"legacy").u8(0).uv(0).uv(10).uv(20).uv(21).count(0);
        e.count(1).uv(11).uv(15).uv(code).u8(0).u8(0).count(0).count(0);
        e
    };
    for (code, kind) in [
        (6, BarrierKind::ForeignOpening),
        (7, BarrierKind::ConditionalEnvelope),
        (8, BarrierKind::IncludeEnvelope),
        (9, BarrierKind::MacroEnvelope),
    ] {
        let ok = MembersFact::from_bytes(with_barrier(code).as_bytes()).unwrap();
        assert_eq!(ok.openings[0].barriers, vec![MemberBarrier { lo: 11, hi: 15, kind }]);
        assert_eq!(MembersFact::from_bytes(&ok.to_bytes()).unwrap(), ok);
        assert_eq!(kind.code(), code);
    }
    let err = MembersFact::from_bytes(with_barrier(10).as_bytes()).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Malformed);
    // FR10: `unkeyed` round-trips after `in_included_root`; an entry outside the body,
    // empty, unnamed or out of order is malformed, and a blob written before the field
    // (no count) does not decode.
    let with_unkeyed = |unkeyed: Vec<UnkeyedUnit>| MembersFact {
        openings: vec![NamespaceOpening { unkeyed, ..one(false, false).openings[0].clone() }],
        outside: Vec::new(),
    };
    let uk = |lo: u64, hi: u64, name: &str| UnkeyedUnit {
        lo,
        hi,
        name: name.to_owned(),
        cause: "indeterminate: unaccounted key/cycle".to_owned(),
    };
    let good =
        with_unkeyed(vec![uk(2, 5, "legacy::rf"), uk(2, 5, "legacy::rg"), uk(5, 7, "legacy::C")]);
    assert_eq!(MembersFact::from_bytes(&good.to_bytes()).unwrap(), good);
    for bad in [
        vec![uk(0, 5, "legacy::rf")],
        vec![uk(2, 9, "legacy::rf")],
        vec![uk(4, 4, "legacy::rf")],
        vec![uk(2, 5, "")],
        vec![uk(5, 7, "legacy::C"), uk(2, 5, "legacy::rf")],
        vec![uk(2, 5, "legacy::rf"), uk(2, 5, "legacy::rf")],
    ] {
        let f = with_unkeyed(bad);
        assert!(f.validate().is_err(), "{f:?}");
        let mut e = Encoder::new();
        e.count(1).count(1).bytes(b"legacy").u8(0).uv(0).uv(1).uv(8).uv(9);
        e.count(1).uv(2).uv(7).digest(&d(1)).count(0).u8(0).u8(0);
        let op = &f.openings[0];
        e.count(op.unkeyed.len());
        for u in &op.unkeyed {
            e.uv(u.lo).uv(u.hi).str(&u.name).str(&u.cause);
        }
        e.count(0);
        assert_eq!(MembersFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    }
    let mut e = Encoder::new();
    e.count(1).count(1).bytes(b"legacy").u8(0).uv(0).uv(1).uv(8).uv(9);
    e.count(1).uv(2).uv(7).digest(&d(1)).count(0).u8(0).u8(0).count(0);
    assert!(MembersFact::from_bytes(e.as_bytes()).is_err());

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

    // Unassigned section ID 30 MUST remain UnknownSection (36 and 37 are
    // WP-154's `token_use` and `watched_rows`, 38 is WP-174's `insertions`,
    // 39 is WP-294's `token_homes`, and 40 and 41 are WP-175's `facts` and
    // `consulted`).
    {
        let id = 30u64;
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
    // FR10: `unkeyed_unit` (3) round-trips at the block's bounds.
    let mut fp_uk = fp.clone();
    fp_uk.blocks[1].refusals.insert(
        0,
        BlockRefusal { lo: 50, hi: 121, kind: BlockRefusalKind::UnkeyedUnit, pins: vec![d(4)] },
    );
    assert_eq!(FileBasisPart::from_bytes(&fp_uk.to_bytes()).unwrap(), fp_uk);
    assert_eq!(BlockRefusalKind::from_code(3), Some(BlockRefusalKind::UnkeyedUnit));
    assert_eq!(BlockRefusalKind::UnkeyedUnit.name(), "unkeyed_unit");
    // WP-193 FR3 (WC3): `nested_opening` (4) round-trips at the block's bounds; 5 is unlisted.
    let mut fp_no = fp.clone();
    fp_no.blocks[1].refusals.insert(
        0,
        BlockRefusal { lo: 50, hi: 121, kind: BlockRefusalKind::NestedOpening, pins: vec![d(4)] },
    );
    assert_eq!(FileBasisPart::from_bytes(&fp_no.to_bytes()).unwrap(), fp_no);
    assert_eq!(BlockRefusalKind::from_code(4), Some(BlockRefusalKind::NestedOpening));
    assert_eq!(BlockRefusalKind::NestedOpening.name(), "nested_opening");
    // WP-193 FR4 (WD1): `to_ambiguous` (5) round-trips at the block's bounds; 6 is
    // unlisted, and a part carrying it is malformed: the path a fix round 3 reader,
    // which lists 1..=4, takes on 5 (`from_code` is `None`), so it fails closed.
    let mut fp_ta = fp.clone();
    fp_ta.blocks[1].refusals.insert(
        0,
        BlockRefusal { lo: 50, hi: 121, kind: BlockRefusalKind::ToAmbiguous, pins: vec![d(4)] },
    );
    let bytes = fp_ta.to_bytes();
    assert_eq!(FileBasisPart::from_bytes(&bytes).unwrap(), fp_ta);
    assert_eq!(BlockRefusalKind::from_code(5), Some(BlockRefusalKind::ToAmbiguous));
    assert_eq!(BlockRefusalKind::ToAmbiguous.code(), 5);
    assert_eq!(BlockRefusalKind::ToAmbiguous.name(), "to_ambiguous");
    // WP-232 (design 232r §5.5): 6 (`content_key_split`, fix rounds 1 and 2) is reserved
    // and malformed, as is the unlisted 8. WP-252: 7 is `stay_not_honoured` (rule H-F).
    assert_eq!(BlockRefusalKind::from_code(6), None);
    assert_eq!(BlockRefusalKind::from_code(7), Some(BlockRefusalKind::StayNotHonoured));
    assert_eq!(BlockRefusalKind::StayNotHonoured.code(), 7);
    assert_eq!(BlockRefusalKind::StayNotHonoured.name(), "stay_not_honoured");
    assert_eq!(BlockRefusalKind::from_code(8), None);
    let at = bytes.windows(3).position(|w| w == [50, 121, 5]).expect("the refusal's lo, hi, kind");
    {
        let mut snh = bytes.clone();
        snh[at + 2] = 7;
        let back = FileBasisPart::from_bytes(&snh).unwrap();
        assert_eq!(back.blocks[1].refusals[0].kind, BlockRefusalKind::StayNotHonoured);
        assert_eq!(back.to_bytes(), snh);
    }
    for code in [6, 8] {
        let mut unknown = bytes.clone();
        unknown[at + 2] = code;
        assert_eq!(FileBasisPart::from_bytes(&unknown).unwrap_err().kind, ErrorKind::Malformed);
    }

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

// ---------------------------------------------------------------------------
// Fact kind 7 (`lookup_holds`, WP-226): round-trip and reader guards

#[allow(clippy::too_many_lines, reason = "covers every HoldClass, UnitRef, RouteKind and guard")]
#[test]
fn lookup_holds_round_trip_and_reader_guards() {
    // All 7 HoldClass codes and names round-trip; unlisted codes return None.
    for (code, cls, name) in [
        (1, HoldClass::HOp, "h_op"),
        (2, HoldClass::HImp, "h_imp"),
        (3, HoldClass::HDep, "h_dep"),
        (4, HoldClass::HRo, "h_ro"),
        (5, HoldClass::HEnt, "h_ent"),
        (6, HoldClass::HNamed, "h_named"),
        (7, HoldClass::HReach, "h_reach"),
    ] {
        assert_eq!(cls.code(), code);
        assert_eq!(HoldClass::from_code(code), Some(cls));
        assert_eq!(cls.name(), name);
    }
    assert_eq!(HoldClass::from_code(0), None);
    assert_eq!(HoldClass::from_code(8), None);

    // Round-trip every HoldClass, UnitRef (Keyed, Pinned, Fixed), and RouteKind
    // (AdlNs single/multi, OrdNs, OrdUdir, mixed ADL+ordinary).
    let mut rows = vec![
        HoldRow {
            class: HoldClass::HOp,
            site: 10,
            holder: None,
            routes: vec![HoldRoute {
                found: UnitRef::Keyed(d(1)),
                kind: RouteKind::AdlNs {
                    bringers: vec![UnitRef::Keyed(d(2)), UnitRef::Keyed(d(3))],
                },
            }],
        },
        HoldRow {
            class: HoldClass::HImp,
            site: 20,
            holder: None,
            routes: vec![HoldRoute {
                found: UnitRef::Pinned,
                kind: RouteKind::AdlNs { bringers: vec![UnitRef::Keyed(d(4)), UnitRef::Fixed] },
            }],
        },
        HoldRow {
            class: HoldClass::HDep,
            site: 30,
            holder: Some(UnitRef::Keyed(d(5))),
            routes: vec![
                HoldRoute {
                    found: UnitRef::Keyed(d(1)),
                    kind: RouteKind::AdlNs { bringers: vec![UnitRef::Pinned] },
                },
                HoldRoute { found: UnitRef::Keyed(d(1)), kind: RouteKind::OrdNs },
            ],
        },
        HoldRow {
            class: HoldClass::HRo,
            site: 40,
            holder: Some(UnitRef::Fixed),
            routes: vec![HoldRoute { found: UnitRef::Keyed(d(6)), kind: RouteKind::OrdNs }],
        },
        HoldRow {
            class: HoldClass::HEnt,
            site: 50,
            holder: Some(UnitRef::Keyed(d(7))),
            routes: vec![HoldRoute {
                found: UnitRef::Pinned,
                kind: RouteKind::OrdUdir { directives: vec![UnitRef::Keyed(d(8))] },
            }],
        },
        HoldRow {
            class: HoldClass::HNamed,
            site: 60,
            holder: None,
            routes: vec![HoldRoute {
                found: UnitRef::Fixed,
                kind: RouteKind::AdlNs { bringers: vec![UnitRef::Keyed(d(9))] },
            }],
        },
    ];
    rows.sort_by(|a, b| (&a.routes, &a.holder).cmp(&(&b.routes, &b.holder)));
    let fact = LookupHoldsFact { rows };
    fact.validate().unwrap();
    let bytes = fact.to_bytes();
    let back = LookupHoldsFact::from_bytes(&bytes).unwrap();
    assert_eq!(back, fact);
    assert_eq!(back.to_bytes(), bytes);

    // HoldRoute orders ADL routes before OrdNs before OrdUdir regardless of `found`.
    let r_adl = HoldRoute {
        found: UnitRef::Fixed,
        kind: RouteKind::AdlNs { bringers: vec![UnitRef::Fixed] },
    };
    let r_ord = HoldRoute { found: UnitRef::Keyed(d(1)), kind: RouteKind::OrdNs };
    let r_udir = HoldRoute {
        found: UnitRef::Keyed(d(1)),
        kind: RouteKind::OrdUdir { directives: vec![UnitRef::Keyed(d(1))] },
    };
    assert!(r_adl < r_ord && r_ord < r_udir);

    // Reader guard 1: empty LookupHoldsFact rejected.
    let mut e = Encoder::new();
    e.count(0);
    assert_eq!(LookupHoldsFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    assert!(LookupHoldsFact { rows: Vec::new() }.validate().is_err());

    // Reader guard 2: unlisted HoldClass (0, 8) rejected.
    for bad_cls in [0u64, 8] {
        let mut e = Encoder::new();
        e.count(1).uv(bad_cls).uv(10).u8(0).count(1).uv(2).uv(1).count(1).uv(3);
        assert_eq!(
            LookupHoldsFact::from_bytes(e.as_bytes()).unwrap_err().kind,
            ErrorKind::Malformed
        );
    }

    // Reader guard 3: invalid holder boolean byte (2) rejected.
    let mut e = Encoder::new();
    e.count(1).uv(1).uv(10).u8(2).count(1).uv(2).uv(1).count(1).uv(3);
    assert_eq!(LookupHoldsFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // Reader guard 4: empty routes rejected.
    let mut e = Encoder::new();
    e.count(1).uv(1).uv(10).u8(0).count(0);
    assert_eq!(LookupHoldsFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    assert!(
        LookupHoldsFact {
            rows: vec![HoldRow {
                class: HoldClass::HOp,
                site: 0,
                holder: None,
                routes: Vec::new(),
            }],
        }
        .validate()
        .is_err()
    );

    // Reader guard 5: unlisted UnitRef tag (0, 4) rejected.
    for bad_unit in [0u64, 4] {
        let mut e = Encoder::new();
        e.count(1).uv(1).uv(10).u8(0).count(1).uv(bad_unit).uv(1).count(1).uv(3);
        assert_eq!(
            LookupHoldsFact::from_bytes(e.as_bytes()).unwrap_err().kind,
            ErrorKind::Malformed
        );
    }

    // Reader guard 6: unlisted RouteKind tag (0, 5) and the retired tag 3 (WP-245) rejected.
    for bad_kind in [0u64, 3, 5] {
        let mut e = Encoder::new();
        e.count(1).uv(1).uv(10).u8(0).count(1).uv(2).uv(bad_kind);
        assert_eq!(
            LookupHoldsFact::from_bytes(e.as_bytes()).unwrap_err().kind,
            ErrorKind::Malformed
        );
    }

    // Reader guard 7: AdlNs with empty bringers rejected.
    let mut e = Encoder::new();
    e.count(1).uv(1).uv(10).u8(0).count(1).uv(2).uv(1).count(0);
    assert_eq!(LookupHoldsFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    assert!(
        HoldRow {
            class: HoldClass::HOp,
            site: 0,
            holder: None,
            routes: vec![HoldRoute {
                found: UnitRef::Pinned,
                kind: RouteKind::AdlNs { bringers: Vec::new() },
            }],
        }
        .validate()
        .is_err()
    );

    // Reader guard 8: AdlNs with unsorted or duplicate bringers rejected.
    for (b1, b2) in [(d(2), d(1)), (d(2), d(2))] {
        let mut e = Encoder::new();
        e.count(1)
            .uv(1)
            .uv(10)
            .u8(0)
            .count(1)
            .uv(2)
            .uv(1)
            .count(2)
            .uv(1)
            .digest(&b1)
            .uv(1)
            .digest(&b2);
        assert_eq!(
            LookupHoldsFact::from_bytes(e.as_bytes()).unwrap_err().kind,
            ErrorKind::Malformed
        );
    }

    // Reader guard 9: unsorted or duplicate routes (including OrdNs before AdlNs) rejected.
    let mut e = Encoder::new();
    // OrdNs followed by AdlNs (out of ADL-first order):
    e.count(1).uv(1).uv(10).u8(1).uv(3).count(2).uv(2).uv(2).uv(2).uv(1).count(1).uv(3);
    assert_eq!(LookupHoldsFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // Reader guard 10: ordinary route with holder = None rejected.
    let mut e = Encoder::new();
    e.count(1).uv(1).uv(10).u8(0).count(1).uv(2).uv(2);
    assert_eq!(LookupHoldsFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    // OrdUdir with holder = None rejected too.
    let mut e = Encoder::new();
    e.count(1).uv(1).uv(10).u8(0).count(1).uv(2).uv(4).count(1).uv(3);
    assert_eq!(LookupHoldsFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // WP-245: `ord_udir` (tag 4) holds every directive of the path as a non-empty,
    // strictly ascending list; the single-directive tag 3 is retired, so a blob written
    // before WP-245 fails to decode instead of being read as a list.
    let holder_fixed = |e: &mut Encoder| {
        e.count(1).uv(1).uv(10).u8(1).uv(3).count(1).uv(2);
    };
    let mut e = Encoder::new();
    holder_fixed(&mut e);
    e.uv(3).uv(2);
    let err = LookupHoldsFact::from_bytes(e.as_bytes()).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Malformed, "retired tag 3: {err:?}");
    let mut e = Encoder::new();
    holder_fixed(&mut e);
    e.uv(4).count(0);
    assert_eq!(LookupHoldsFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    let mut e = Encoder::new();
    holder_fixed(&mut e);
    e.uv(4).count(2).uv(3).uv(2); // fixed, pinned: not ascending
    assert_eq!(LookupHoldsFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    let mut e = Encoder::new();
    holder_fixed(&mut e);
    e.uv(4).count(2).uv(2).uv(2); // pinned twice: not strictly ascending
    assert_eq!(LookupHoldsFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    let mut e = Encoder::new();
    holder_fixed(&mut e);
    e.uv(4).count(2).uv(2).uv(3);
    let two = LookupHoldsFact::from_bytes(e.as_bytes()).unwrap();
    assert_eq!(
        two.rows[0].routes[0].kind,
        RouteKind::OrdUdir { directives: vec![UnitRef::Pinned, UnitRef::Fixed] }
    );
    assert_eq!(two.to_bytes(), e.as_bytes());
    let empty = HoldRow {
        class: HoldClass::HOp,
        site: 0,
        holder: Some(UnitRef::Fixed),
        routes: vec![HoldRoute {
            found: UnitRef::Pinned,
            kind: RouteKind::OrdUdir { directives: Vec::new() },
        }],
    };
    assert!(empty.validate().is_err());
    assert!(LookupHoldsFact::from_rows(vec![empty]).is_err());
    // `from_rows` canonicalises a path's units to a set (sorted, deduplicated).
    let chain = LookupHoldsFact::from_rows(vec![HoldRow {
        class: HoldClass::HOp,
        site: 0,
        holder: Some(UnitRef::Keyed(d(5))),
        routes: vec![HoldRoute {
            found: UnitRef::Keyed(d(4)),
            kind: RouteKind::OrdUdir {
                directives: vec![UnitRef::Pinned, UnitRef::Keyed(d(9)), UnitRef::Pinned],
            },
        }],
    }])
    .unwrap();
    assert_eq!(
        chain.rows[0].routes[0].kind,
        RouteKind::OrdUdir { directives: vec![UnitRef::Keyed(d(9)), UnitRef::Pinned] }
    );

    // Reader guard 11: ADL-only row with holder = Some(...) rejected.
    let mut e = Encoder::new();
    e.count(1).uv(1).uv(10).u8(1).uv(3).count(1).uv(2).uv(1).count(1).uv(3);
    assert_eq!(LookupHoldsFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
    assert!(
        HoldRow {
            class: HoldClass::HOp,
            site: 0,
            holder: Some(UnitRef::Fixed),
            routes: vec![HoldRoute {
                found: UnitRef::Pinned,
                kind: RouteKind::AdlNs { bringers: vec![UnitRef::Fixed] },
            }],
        }
        .validate()
        .is_err()
    );

    // Reader guard 12: duplicate (routes, holder) even with distinct class/site rejected.
    let mut e = Encoder::new();
    e.count(2)
        .uv(1)
        .uv(10)
        .u8(0)
        .count(1)
        .uv(2)
        .uv(1)
        .count(1)
        .uv(3)
        .uv(2)
        .uv(99)
        .u8(0)
        .count(1)
        .uv(2)
        .uv(1)
        .count(1)
        .uv(3);
    assert_eq!(LookupHoldsFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // Reader guard 13: FactBlob::from_bytes rejects malformed kind 7 payload.
    let mut bad_payload = Encoder::new();
    bad_payload.count(0);
    let mut e = Encoder::new();
    e.uv(1).bytes(b"/src/a.h").count(1).uv(FACT_KIND_LOOKUP_HOLDS).bytes(bad_payload.as_bytes());
    assert_eq!(FactBlob::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
}

#[test]
fn ordinary_lookup_accepts_only_single_direct_dependent_routes() {
    let direct = HoldRoute { found: UnitRef::Keyed(d(2)), kind: RouteKind::OrdNs };
    let another = HoldRoute { found: UnitRef::Keyed(d(3)), kind: RouteKind::OrdNs };
    let indirect = HoldRoute {
        found: UnitRef::Keyed(d(2)),
        kind: RouteKind::OrdUdir { directives: vec![UnitRef::Pinned] },
    };
    for (class, routes, accepted) in [
        (HoldClass::HDep, vec![direct.clone()], true),
        (HoldClass::HOp, vec![direct.clone()], false),
        (HoldClass::HDep, vec![direct, another], false),
        (HoldClass::HDep, vec![indirect], false),
    ] {
        let fact = LookupHoldsFact::from_rows(vec![HoldRow {
            class,
            site: 7,
            holder: Some(UnitRef::Keyed(d(1))),
            routes,
        }])
        .unwrap();
        let row = fact.into_ordinary_lookup_row();
        assert_eq!(row.kind, FACT_KIND_ORDINARY_LOOKUP);
        let mut e = Encoder::new();
        e.uv(1).bytes(b"/src/a.h").count(1).uv(row.kind).bytes(&row.payload);
        let decoded = FactBlob::from_bytes(e.as_bytes());
        if accepted {
            assert_eq!(decoded.unwrap().row(row.kind), Some(row.payload.as_slice()));
        } else {
            assert_eq!(decoded.unwrap_err().kind, ErrorKind::Malformed);
        }
    }
}

/// WP-226 FR1 F3: total orders on `UnitRef`, `Option<UnitRef>`, `RouteKind`, `HoldRoute`,
/// and per-blob deduplication precedence (`LookupHoldsFact::from_rows` keeps least `(class, site)`).
#[test]
fn lookup_holds_from_rows_dedup_precedence() {
    // UnitRef total order: Keyed(d1) < Keyed(d2) < Pinned < Fixed.
    assert!(UnitRef::Keyed(d(1)) < UnitRef::Keyed(d(2)));
    assert!(UnitRef::Keyed(d(0xff)) < UnitRef::Pinned);
    assert!(UnitRef::Pinned < UnitRef::Fixed);

    // Option<UnitRef> order: None < Some(Keyed) < Some(Pinned) < Some(Fixed).
    assert!(None::<UnitRef> < Some(UnitRef::Keyed(d(0))));
    assert!(Some(UnitRef::Keyed(d(1))) < Some(UnitRef::Pinned));
    assert!(Some(UnitRef::Pinned) < Some(UnitRef::Fixed));

    // RouteKind order: AdlNs (lexicographic bringers) < OrdNs < OrdUdir (by directive).
    let a1 = RouteKind::AdlNs { bringers: vec![UnitRef::Keyed(d(1))] };
    let a12 = RouteKind::AdlNs { bringers: vec![UnitRef::Keyed(d(1)), UnitRef::Keyed(d(2))] };
    let a2 = RouteKind::AdlNs { bringers: vec![UnitRef::Keyed(d(2))] };
    let ord = RouteKind::OrdNs;
    let u1 = RouteKind::OrdUdir { directives: vec![UnitRef::Keyed(d(1))] };
    let up = RouteKind::OrdUdir { directives: vec![UnitRef::Pinned] };
    let uf = RouteKind::OrdUdir { directives: vec![UnitRef::Fixed] };
    assert!(a1 < a12 && a12 < a2 && a2 < ord && ord < u1 && u1 < up && up < uf);

    // Per-blob dedup precedence: same (routes, holder) keeps least HoldClass code first
    // (h_op = 1 beats h_named = 6 even when h_named has a smaller site offset), then least site.
    let mk_row = |class, site, bringers| HoldRow {
        class,
        site,
        holder: None,
        routes: vec![HoldRoute {
            found: UnitRef::Keyed(d(1)),
            kind: RouteKind::AdlNs { bringers },
        }],
    };
    // Both input orders (h_named before h_op, and h_op before h_named) must yield h_op@500.
    let f_ab = LookupHoldsFact::from_rows(vec![
        mk_row(HoldClass::HNamed, 10, vec![UnitRef::Keyed(d(3)), UnitRef::Keyed(d(2))]),
        mk_row(
            HoldClass::HOp,
            500,
            vec![UnitRef::Keyed(d(2)), UnitRef::Keyed(d(3)), UnitRef::Keyed(d(2))],
        ),
    ])
    .unwrap();
    let f_ba = LookupHoldsFact::from_rows(vec![
        mk_row(HoldClass::HOp, 500, vec![UnitRef::Keyed(d(2)), UnitRef::Keyed(d(3))]),
        mk_row(HoldClass::HNamed, 10, vec![UnitRef::Keyed(d(2)), UnitRef::Keyed(d(3))]),
    ])
    .unwrap();
    assert_eq!(f_ab, f_ba);
    assert_eq!(f_ab.rows.len(), 1);
    assert_eq!(f_ab.rows[0].class, HoldClass::HOp);
    assert_eq!(f_ab.rows[0].site, 500);
    assert_eq!(
        f_ab.rows[0].routes[0].kind,
        RouteKind::AdlNs { bringers: vec![UnitRef::Keyed(d(2)), UnitRef::Keyed(d(3))] }
    );
    assert_eq!(LookupHoldsFact::from_bytes(&f_ab.to_bytes()).unwrap(), f_ab);

    // Same class, different site: least site wins regardless of input order.
    let f_site = LookupHoldsFact::from_rows(vec![
        mk_row(HoldClass::HDep, 200, vec![UnitRef::Pinned]),
        mk_row(HoldClass::HDep, 50, vec![UnitRef::Pinned]),
    ])
    .unwrap();
    assert_eq!(f_site.rows.len(), 1);
    assert_eq!(f_site.rows[0].class, HoldClass::HDep);
    assert_eq!(f_site.rows[0].site, 50);

    // Validation failures in `from_rows`.
    assert!(LookupHoldsFact::from_rows(Vec::new()).is_err());
    assert!(
        LookupHoldsFact::from_rows(vec![HoldRow {
            class: HoldClass::HOp,
            site: 1,
            holder: None,
            routes: Vec::new(),
        }])
        .is_err()
    );
    assert!(LookupHoldsFact::from_rows(vec![mk_row(HoldClass::HOp, 1, Vec::new())]).is_err());
    assert!(
        LookupHoldsFact::from_rows(vec![HoldRow {
            class: HoldClass::HOp,
            site: 1,
            holder: None,
            routes: vec![HoldRoute { found: UnitRef::Pinned, kind: RouteKind::OrdNs }],
        }])
        .is_err()
    );
    assert!(
        LookupHoldsFact::from_rows(vec![HoldRow {
            class: HoldClass::HOp,
            site: 1,
            holder: Some(UnitRef::Fixed),
            routes: vec![HoldRoute {
                found: UnitRef::Pinned,
                kind: RouteKind::AdlNs { bringers: vec![UnitRef::Fixed] },
            }],
        }])
        .is_err()
    );
}

/// WP-226 closing MF-2a (repro `zz_r226_class_is_not_in_dedup_key`): two rows differing only
/// by `HoldClass` (`h_op` vs `h_named`, identical `(routes, holder)`) are a duplicate on the
/// wire and MUST fail both `LookupHoldsFact::validate` and `LookupHoldsFact::from_bytes`.
#[test]
fn lookup_holds_class_is_not_in_dedup_key() {
    let k = d(1);
    let mk = |class| HoldRow {
        class,
        site: 1,
        holder: None,
        routes: vec![HoldRoute {
            found: UnitRef::Keyed(k),
            kind: RouteKind::AdlNs { bringers: vec![UnitRef::Pinned] },
        }],
    };
    let dup = LookupHoldsFact { rows: vec![mk(HoldClass::HOp), mk(HoldClass::HNamed)] };
    assert!(dup.validate().is_err(), "duplicate (routes, holder) differing only in class");

    // Same duplicate encoded directly on the wire must fail `from_bytes` with `Malformed`.
    let mut enc = Encoder::new();
    enc.count(2);
    for cls in [HoldClass::HOp, HoldClass::HNamed] {
        enc.uv(cls.code()).uv(1).u8(0).count(1).uv(1).digest(&k).uv(1).count(1).uv(2);
    }
    assert_eq!(LookupHoldsFact::from_bytes(enc.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);
}

#[test]
fn policy_key_target_round_trip_and_guards() {
    let k1 = d(0xab);
    let k2 = d(0xcd);
    let h1 = k1.to_string();
    let h2 = k2.to_string();

    let text = format!(
        "# key-disambiguated policy\n\
         stay @{h2}\n\
         stay legacy::KeepMe\n\
         stay legacy::TS<int *>\n\
         stay legacy::operator*\n\
         moves @{h1}  # inline comment\n\
         adl-hook swap\n"
    );
    let p = Policy::parse(&text).unwrap();
    p.validate().unwrap();
    assert_eq!(p.entries[0].target_key_prefix(), Some(h2.as_str()));
    assert!(
        p.entries
            .iter()
            .any(|e| e.kind == PolicyKind::Moves && e.target_key_prefix() == Some(h1.as_str()))
    );
    assert!(
        p.entries.iter().any(|e| e.kind == PolicyKind::Stay && e.target == "legacy::TS<int *>")
    );
    assert!(
        p.entries.iter().any(|e| e.kind == PolicyKind::Stay && e.target == "legacy::operator*")
    );

    // Display -> Policy::parse round-trips identically.
    let rendered = p.to_string();
    assert_eq!(Policy::parse(&rendered).unwrap(), p);

    // Binary and JSON round-trip through BasisRoot.
    let stay = StaySetPart { entries: Vec::new(), kept: Vec::new(), local_kept: Vec::new() };
    let res = ResidentsPart { existing: Vec::new(), existing_local: Vec::new() };
    let pins = PinsPart { pins: Vec::new() };
    let root = BasisRoot {
        rule: rule(),
        policy: p.clone(),
        observers: vec![d(1)],
        stay_set: stay.content_id(),
        residents: res.content_id(),
        pins: pins.content_id(),
        files: Vec::new(),
        extensions: Vec::new(),
    };
    let wire = root.to_bytes();
    assert_eq!(BasisRoot::from_bytes(&wire).unwrap(), root);
    let json = root.to_json();
    assert_eq!(BasisRoot::from_json(&json).unwrap(), root);

    // Malformed `@<key>` targets and disallowed directives are rejected by `Policy::parse`.
    for bad in [
        "stay @\n".to_owned(),
        "moves @\n".to_owned(),
        "stay @deadbeef\n".to_owned(),
        format!("stay @{}\n", &h1[..15]),
        format!("stay @{h1}0\n"),
        format!("stay @{}\n", h1.to_uppercase()),
        format!("stay @{h1} extra\n"),
        format!("stay @ {h1}\n"),
        format!("stay ::@{h1}\n"),
        format!("moves ::@{h1}\n"),
        format!("adl-hook @{h1}\n"),
        format!("stay @{h1}\nstay @{h1}\n"),
    ] {
        assert!(Policy::parse(&bad).is_err(), "expected parse error for `{bad}`");
    }

    // Valid operator/pointer forms remain accepted.
    for good in [
        "stay legacy::operator*(legacy::A, legacy::A)\n",
        "stay legacy::operator->*\n",
        "stay legacy::S::operator int*()\n",
    ] {
        let parsed =
            Policy::parse(good).unwrap_or_else(|e| panic!("unexpected error on `{good}`: {e}"));
        parsed.validate().unwrap();
        assert_eq!(Policy::parse(&parsed.to_string()).unwrap(), parsed);
    }

    // `Policy::validate` and `BasisRoot` wire/JSON readers reject invalid `@<key>` entries.
    for bad_entry in [
        PolicyEntry { kind: PolicyKind::AdlHook, target: format!("@{h1}") },
        PolicyEntry { kind: PolicyKind::Stay, target: "@not-hex".to_owned() },
        PolicyEntry { kind: PolicyKind::Stay, target: format!("@{}", &h1[..15]) },
        PolicyEntry { kind: PolicyKind::Moves, target: format!("@{}", h1.to_uppercase()) },
        PolicyEntry { kind: PolicyKind::Stay, target: "@".to_owned() },
    ] {
        let bad_policy = Policy { entries: vec![bad_entry] };
        assert!(bad_policy.validate().is_err(), "expected validate error for {bad_policy:?}");
        let mut bad_root = root.clone();
        bad_root.policy = bad_policy;
        let bad_json = bad_root.to_json();
        assert!(BasisRoot::from_json(&bad_json).is_err(), "JSON reader must reject invalid @key");
    }
}

#[test]
fn policy_key_prefix_16_to_64() {
    let k1 = d(0xab);
    let h1 = k1.to_string();

    // 15 hex digits is refused by parse, validate, and `unit_ref::is_valid_hex_prefix` (kills U3).
    assert!(!unit_ref::is_valid_hex_prefix(&h1[..15]));
    assert!(Policy::parse(&format!("stay @{}\n", &h1[..15])).is_err());
    assert!(
        Policy {
            entries: vec![PolicyEntry {
                kind: PolicyKind::Stay,
                target: format!("@{}", &h1[..15])
            }],
        }
        .validate()
        .is_err()
    );

    // 16..=64 lower-case hex digits are accepted and round-trip verbatim.
    for len in [16usize, 17, 24, 32, 63, 64] {
        let prefix = &h1[..len];
        assert!(unit_ref::is_valid_hex_prefix(prefix), "len {len}");
        let p = Policy::parse(&format!("stay @{prefix}\nmoves @{prefix}\n")).unwrap();
        p.validate().unwrap();
        assert_eq!(p.entries[0].target_key_prefix(), Some(prefix));
        assert_eq!(p.entries[1].target_key_prefix(), Some(prefix));
        assert_eq!(Policy::parse(&p.to_string()).unwrap(), p);
    }

    // 65 digits, uppercase, and non-hex are refused.
    assert!(!unit_ref::is_valid_hex_prefix(&format!("{h1}0")));
    assert!(!unit_ref::is_valid_hex_prefix(&h1[..16].to_uppercase()));
    assert!(!unit_ref::is_valid_hex_prefix("0123456789abcdefg"));

    // `unit_ref::resolve` and `short_labels`: unique, missing, ambiguous, and 16-digit collision.
    let mut a_bytes = [0x11u8; 32];
    let mut b_bytes = [0x11u8; 32];
    a_bytes[8] = 0xaa;
    b_bytes[8] = 0xbb;
    let a = Digest(a_bytes);
    let b = Digest(b_bytes);
    let c = d(0x22);
    let ids = [a, b, c];

    let a_hex = a.to_string();
    let b_hex = b.to_string();
    let c_hex = c.to_string();

    assert_eq!(unit_ref::resolve(&c_hex[..16], &ids), Resolution::One(c));
    assert_eq!(unit_ref::resolve(&a_hex[..18], &ids), Resolution::One(a));
    assert_eq!(unit_ref::resolve(&b_hex[..18], &ids), Resolution::One(b));
    assert_eq!(unit_ref::resolve(&a_hex[..16], &ids), Resolution::Many(vec![a, b]));
    assert_eq!(unit_ref::resolve("ffffffffffffffff", &ids), Resolution::None);
    assert_eq!(unit_ref::resolve(&c_hex[..15], &ids), Resolution::None);

    // `short_labels`: colliding first 16 digits print full 64; unique prints 16.
    let labels = unit_ref::short_labels(&ids);
    assert_eq!(labels.get(&a), Some(&a_hex));
    assert_eq!(labels.get(&b), Some(&b_hex));
    assert_eq!(labels.get(&c), Some(&c_hex[..16].to_owned()));
}

#[test]
fn policy_target_with_hash_refused_by_validate() {
    let stay = StaySetPart { entries: Vec::new(), kept: Vec::new(), local_kept: Vec::new() };
    let res = ResidentsPart { existing: Vec::new(), existing_local: Vec::new() };
    let pins = PinsPart { pins: Vec::new() };
    let base_root = BasisRoot {
        rule: rule(),
        policy: Policy::empty(),
        observers: vec![d(1)],
        stay_set: stay.content_id(),
        residents: res.content_id(),
        pins: pins.content_id(),
        files: Vec::new(),
        extensions: Vec::new(),
    };

    for bad_target in [
        "legacy::f # comment",
        "legacy::f#x",
        "legacy::f\nstay legacy::g",
        "legacy::f\rlegacy::g",
        "legacy::f\0g",
    ] {
        let p = Policy {
            entries: vec![PolicyEntry { kind: PolicyKind::Stay, target: bad_target.to_owned() }],
        };
        assert!(p.validate().is_err(), "validate must refuse `{bad_target:?}`");
        let mut r = base_root.clone();
        r.policy = p;
        let json = r.to_json();
        assert!(BasisRoot::from_json(&json).is_err(), "JSON reader must refuse `{bad_target:?}`");
    }
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "covers wire bits 3/4, old blobs, validation guards, renderings, and Index"
)]
fn ownership_entry_designator_wire_round_trip_and_guards() {
    let d_declared = Designator {
        scope: vec![
            ScopeSeg::named(b"legacy".to_vec(), false),
            ScopeSeg::named(b"v1".to_vec(), true),
        ],
        name: Name::Identifier(b"In".to_vec()),
        spelling: b"In".to_vec(),
        how: DesignatorHow::Declared,
    };
    let d_block = Designator {
        scope: vec![ScopeSeg::named(b"legacy".to_vec(), false)],
        name: Name::Operator(22),
        spelling: b"operator<<".to_vec(),
        how: DesignatorHow::BlockFirst,
    };
    let d_friend = Designator {
        scope: vec![ScopeSeg::named(b"legacy".to_vec(), false), ScopeSeg::unnamed(false)],
        name: Name::LiteralOperator(b"_x".to_vec()),
        spelling: b"operator\"\"_x".to_vec(),
        how: DesignatorHow::FriendFirst,
    };

    // Round-trip `has_designator` (bit 3) and `no_designator` (bit 4) through `OwnershipFact`.
    let fact = OwnershipFact {
        entities: vec![
            OwnershipEntry {
                key: d(1),
                kind: KeyKind::Class,
                dependency: false,
                rebuilt_opening: false,
                is_unit: true,
                unit: None,
                designator: Some(d_declared.clone()),
                designator_known: true,
                name: "legacy::v1::In".to_owned(),
                namespace_path: vec![b"legacy".to_vec(), b"v1".to_vec()],
            },
            OwnershipEntry {
                key: d(2),
                kind: KeyKind::Function,
                dependency: true,
                rebuilt_opening: false,
                is_unit: true,
                unit: None,
                designator: Some(d_block.clone()),
                designator_known: true,
                name: "operator<<".to_owned(),
                namespace_path: vec![b"legacy".to_vec()],
            },
            OwnershipEntry {
                key: d(3),
                kind: KeyKind::Function,
                dependency: false,
                rebuilt_opening: false,
                is_unit: false,
                unit: Some(d(1)),
                designator: None,
                designator_known: true,
                name: "legacy::In::operator int()".to_owned(),
                namespace_path: vec![b"legacy".to_vec()],
            },
        ],
        local: vec![OwnershipEntry {
            key: d(4),
            kind: KeyKind::Function,
            dependency: false,
            rebuilt_opening: false,
            is_unit: true,
            unit: None,
            designator: Some(d_friend.clone()),
            designator_known: true,
            name: "legacy::(anonymous namespace)::operator\"\"_x".to_owned(),
            namespace_path: vec![b"legacy".to_vec(), b"(anonymous namespace)".to_vec()],
        }],
    };
    fact.validate().unwrap();
    let bytes = fact.to_bytes();
    assert_eq!(OwnershipFact::from_bytes(&bytes).unwrap(), fact);

    // Old blob (neither bit 3 nor bit 4) decodes as `designator: None, designator_known: false`.
    let mut old_enc = Encoder::new();
    old_enc
        .count(1)
        .digest(&d(1))
        .uv(KeyKind::Class.code())
        .u8(0)
        .str("legacy::Old")
        .count(1)
        .bytes(b"legacy")
        .count(0);
    let old_fact = OwnershipFact::from_bytes(old_enc.as_bytes()).unwrap();
    assert_eq!(old_fact.entities[0].designator, None);
    assert!(!old_fact.entities[0].designator_known);

    // In-memory validation rejects `designator: Some(_)` with `designator_known: false`.
    let bad_known = OwnershipFact {
        entities: vec![OwnershipEntry {
            key: d(1),
            kind: KeyKind::Class,
            dependency: false,
            rebuilt_opening: false,
            is_unit: true,
            unit: None,
            designator: Some(d_declared.clone()),
            designator_known: false,
            name: "legacy::In".to_owned(),
            namespace_path: vec![b"legacy".to_vec()],
        }],
        local: Vec::new(),
    };
    assert!(bad_known.validate().is_err());

    // Invalid Designators rejected by `validate()`.
    for bad in [
        // Disallowed `Name` variant (`Constructor`).
        Designator {
            scope: vec![],
            name: Name::Constructor,
            spelling: b"S".to_vec(),
            how: DesignatorHow::Declared,
        },
        // Empty spelling.
        Designator {
            scope: vec![],
            name: Name::Identifier(b"f".to_vec()),
            spelling: Vec::new(),
            how: DesignatorHow::Declared,
        },
        // Spelling with line break / NUL.
        Designator {
            scope: vec![],
            name: Name::Identifier(b"f".to_vec()),
            spelling: b"f\ng".to_vec(),
            how: DesignatorHow::Declared,
        },
        // Unnamed segment with non-empty name.
        Designator {
            scope: vec![ScopeSeg { inline: false, unnamed: true, name: b"x".to_vec() }],
            name: Name::Identifier(b"f".to_vec()),
            spelling: b"f".to_vec(),
            how: DesignatorHow::Declared,
        },
        // Named segment with empty name.
        Designator {
            scope: vec![ScopeSeg { inline: false, unnamed: false, name: Vec::new() }],
            name: Name::Identifier(b"f".to_vec()),
            spelling: b"f".to_vec(),
            how: DesignatorHow::Declared,
        },
    ] {
        assert!(bad.validate().is_err(), "expected invalid designator: {bad:?}");
    }

    // Renderings: inline elision, unnamed never elided, non-inline never elided, > 6 inline cap.
    let mut r_decl = d_declared.renderings();
    r_decl.sort();
    assert_eq!(r_decl, vec![b"legacy::In".to_vec(), b"legacy::v1::In".to_vec()]);
    assert_eq!(d_declared.full_rendering(), b"legacy::v1::In");

    // Unnamed inline segment MUST NOT be elided (kills D4).
    let d_inline_anon = Designator {
        scope: vec![ScopeSeg::named(b"legacy".to_vec(), false), ScopeSeg::unnamed(true)],
        name: Name::Identifier(b"f".to_vec()),
        spelling: b"f".to_vec(),
        how: DesignatorHow::Declared,
    };
    assert_eq!(d_inline_anon.renderings(), vec![b"legacy::(anonymous namespace)::f".to_vec()]);

    // Non-inline segment MUST NOT be elided (kills D4).
    let d_non_inline = Designator {
        scope: vec![
            ScopeSeg::named(b"legacy".to_vec(), false),
            ScopeSeg::named(b"sub".to_vec(), false),
        ],
        name: Name::Identifier(b"Z".to_vec()),
        spelling: b"Z".to_vec(),
        how: DesignatorHow::Declared,
    };
    assert_eq!(d_non_inline.renderings(), vec![b"legacy::sub::Z".to_vec()]);

    // > 6 inline segments: only full and fully elided renderings.
    let d_seven_inline = Designator {
        scope: (0..7).map(|i| ScopeSeg::named(format!("v{i}").into_bytes(), true)).collect(),
        name: Name::Identifier(b"X".to_vec()),
        spelling: b"X".to_vec(),
        how: DesignatorHow::Declared,
    };
    assert_eq!(
        d_seven_inline.renderings(),
        vec![b"X".to_vec(), b"v0::v1::v2::v3::v4::v5::v6::X".to_vec()]
    );

    // `designator::Index`: exact byte equality only — never prefix-matches (kills D2).
    let mut idx = DesignatorIndex::new();
    idx.insert(d(1), &d_block); // `legacy::operator<<`
    assert_eq!(idx.lookup(b"legacy::operator<<"), &[d(1)]);
    assert_eq!(idx.lookup(b"legacy::operator<"), &[]);
    assert_eq!(idx.lookup(b"legacy::operator<<<"), &[]);

    // Ruling on P-b's stop: `using_decl` (3) round-trips; 4 is unlisted.
    let d_using = Designator {
        scope: vec![ScopeSeg::named(b"legacy".to_vec(), false)],
        name: Name::Identifier(b"g".to_vec()),
        spelling: b"g".to_vec(),
        how: DesignatorHow::UsingDecl,
    };
    let mut enc = Encoder::new();
    d_using.encode(&mut enc);
    let mut dec = Decoder::new(enc.as_bytes());
    assert_eq!(Designator::decode(&mut dec).unwrap(), d_using);
    assert_eq!(DesignatorHow::from_code(3), Some(DesignatorHow::UsingDecl));
    assert_eq!(DesignatorHow::from_code(4), None);
}

#[test]
#[allow(clippy::too_many_lines)]
fn destination_fact_and_extension_round_trip_and_guards() {
    // WP-193 FR2: fact kind 32 and root extension 32 (`spec/migrate.md`).
    let fact = DestinationFact {
        decls: vec![
            DestinationDecl {
                depth: 1,
                kind: DestinationKind::Namespace,
                offset: 3,
                what: "namespace".into(),
            },
            DestinationDecl {
                depth: 2,
                kind: DestinationKind::NotNamespace,
                offset: 9,
                what: "class".into(),
            },
        ],
        openings: vec![
            DestinationOpening { offset: 0, close: 30, forbids_tail: true, macro_depth: 0 },
            DestinationOpening { offset: 40, close: 200, forbids_tail: false, macro_depth: 2 },
        ],
    };
    fact.validate().unwrap();
    assert_eq!(DestinationFact::from_bytes(&fact.to_bytes()).unwrap(), fact);
    let row = fact.into_row();
    assert_eq!(row.kind, FACT_KIND_DESTINATION);
    // A blob carrying the row validates it as a built-in kind.
    let blob = FactBlob::new(b"/src/a.h".to_vec(), vec![row]);
    assert_eq!(FactBlob::from_bytes(&blob.to_bytes()).unwrap(), blob);
    let mut bad = Encoder::new();
    bad.count(1).uv(1).uv(9).uv(0).str("namespace").count(0);
    let mut e = Encoder::new();
    e.uv(1).bytes(b"/src/a.h").count(1).uv(FACT_KIND_DESTINATION).bytes(bad.as_bytes());
    assert_eq!(FactBlob::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // Fact guards: empty, depth 0, unknown kind, empty description, not ascending, trailing bytes.
    let guard = |build: &dyn Fn(&mut Encoder)| {
        let mut e = Encoder::new();
        build(&mut e);
        DestinationFact::from_bytes(e.as_bytes()).unwrap_err().kind
    };
    assert_eq!(
        guard(&|e| {
            e.count(0).count(0);
        }),
        ErrorKind::Malformed
    );
    assert_eq!(
        guard(&|e| {
            e.count(1).uv(0).uv(1).uv(0).str("namespace").count(0);
        }),
        ErrorKind::Malformed
    );
    assert_eq!(
        guard(&|e| {
            e.count(1).uv(1).uv(0).uv(0).str("namespace").count(0);
        }),
        ErrorKind::Malformed
    );
    assert_eq!(
        guard(&|e| {
            e.count(1).uv(1).uv(5).uv(0).str("namespace").count(0);
        }),
        ErrorKind::Malformed
    );
    assert_eq!(
        guard(&|e| {
            e.count(1).uv(1).uv(1).uv(0).str("").count(0);
        }),
        ErrorKind::Malformed
    );
    assert_eq!(
        guard(&|e| {
            e.count(2)
                .uv(2)
                .uv(1)
                .uv(0)
                .str("namespace")
                .uv(1)
                .uv(1)
                .uv(0)
                .str("namespace")
                .count(0);
        }),
        ErrorKind::Malformed
    );
    assert_eq!(
        guard(&|e| {
            e.count(2)
                .uv(1)
                .uv(1)
                .uv(0)
                .str("namespace")
                .uv(1)
                .uv(1)
                .uv(0)
                .str("namespace")
                .count(0);
        }),
        ErrorKind::Malformed
    );
    assert_eq!(
        guard(&|e| {
            e.count(1).uv(1).uv(1).uv(0).str("namespace").count(0).u8(0);
        }),
        ErrorKind::Malformed
    );
    // WP-193 FR3: opening guards (records nothing, not ascending, a flag past 1).
    assert_eq!(
        guard(&|e| {
            e.count(0).count(1).uv(4).uv(30).u8(0).uv(0);
        }),
        ErrorKind::Malformed
    );
    assert_eq!(
        guard(&|e| {
            e.count(0).count(2).uv(4).uv(30).u8(1).uv(0).uv(4).uv(30).u8(0).uv(1);
        }),
        ErrorKind::Malformed
    );
    assert_eq!(
        guard(&|e| {
            e.count(0).count(1).uv(4).uv(30).u8(2).uv(0);
        }),
        ErrorKind::Malformed
    );
    // Openings alone are a fact.
    let only = DestinationFact {
        decls: vec![],
        openings: vec![DestinationOpening {
            offset: 4,
            close: 6,
            forbids_tail: false,
            macro_depth: 1,
        }],
    };
    assert_eq!(DestinationFact::from_bytes(&only.to_bytes()).unwrap(), only);
    assert!(DestinationFact { decls: vec![], openings: vec![] }.validate().is_err());
    assert!(
        DestinationFact {
            decls: vec![],
            openings: vec![DestinationOpening {
                offset: 4,
                close: 30,
                forbids_tail: false,
                macro_depth: 0,
            }],
        }
        .validate()
        .is_err()
    );
    // FR4 (WD4): an opening closes at least two bytes after it opens (its `{` and `}`).
    for close in [3, 5] {
        assert!(
            DestinationFact {
                decls: vec![],
                openings: vec![DestinationOpening {
                    offset: 4,
                    close,
                    forbids_tail: true,
                    macro_depth: 0,
                }],
            }
            .validate()
            .is_err()
        );
    }
    assert_eq!(
        guard(&|e| {
            e.count(0).count(1).uv(4).uv(5).u8(1).uv(0);
        }),
        ErrorKind::Malformed
    );
    // A fix round 3 blob (no `close`) is malformed here: its flag byte reads as `close`.
    assert_eq!(
        guard(&|e| {
            e.count(0).count(1).uv(4).u8(1).uv(0);
        }),
        ErrorKind::Malformed
    );
    // And a fix round 3 reader rejects this round's rows: the byte after `offset` (its
    // `forbids_tail`) is `close`'s first byte, 2 or more, never 0 or 1.
    for (offset, close) in [(0, 2), (0, 127), (4, 128), (100, 300), (1 << 20, (1 << 20) + 2)] {
        let o = DestinationOpening { offset, close, forbids_tail: true, macro_depth: 0 };
        let bytes = DestinationFact { decls: vec![], openings: vec![o] }.to_bytes();
        let mut e = Encoder::new();
        e.uv(offset);
        let flag_at = 2 + e.as_bytes().len();
        assert!(bytes[flag_at] >= 2, "{offset} {close}: {bytes:?}");
    }
    // WD1: `ambiguous` (4) is a kind; 5 is unlisted.
    let amb = DestinationFact {
        decls: vec![DestinationDecl {
            depth: 1,
            kind: DestinationKind::Ambiguous,
            offset: 7,
            what: "namespace".into(),
        }],
        openings: vec![],
    };
    assert_eq!(DestinationFact::from_bytes(&amb.to_bytes()).unwrap(), amb);
    assert_eq!(DestinationKind::from_code(4), Some(DestinationKind::Ambiguous));
    assert_eq!(DestinationKind::from_code(5), None);

    // Extension: round trip, the three flag values, lookup by depth.
    let ext = DestinationExtension {
        prefixes: vec![
            DestinationPrefix { depth: 1, inline: true, non_inline: false },
            DestinationPrefix { depth: 2, inline: false, non_inline: true },
            DestinationPrefix { depth: 3, inline: true, non_inline: true },
        ],
    };
    ext.validate().unwrap();
    assert_eq!(DestinationExtension::from_bytes(&ext.to_bytes()).unwrap(), ext);
    assert_eq!(ext.prefix(2), Some(&ext.prefixes[1]));
    assert_eq!(ext.prefix(4), None);
    let guard = |build: &dyn Fn(&mut Encoder)| {
        let mut e = Encoder::new();
        build(&mut e);
        DestinationExtension::from_bytes(e.as_bytes()).unwrap_err().kind
    };
    assert_eq!(
        guard(&|e| {
            e.count(0);
        }),
        ErrorKind::Malformed
    );
    assert_eq!(
        guard(&|e| {
            e.count(1).uv(0).u8(1);
        }),
        ErrorKind::Malformed
    );
    assert_eq!(
        guard(&|e| {
            e.count(1).uv(1).u8(0);
        }),
        ErrorKind::Malformed
    );
    assert_eq!(
        guard(&|e| {
            e.count(1).uv(1).u8(4);
        }),
        ErrorKind::Malformed
    );
    assert_eq!(
        guard(&|e| {
            e.count(2).uv(1).u8(1).uv(1).u8(2);
        }),
        ErrorKind::Malformed
    );
    assert!(DestinationExtension { prefixes: vec![] }.validate().is_err());
    assert!(
        DestinationExtension {
            prefixes: vec![DestinationPrefix { depth: 1, inline: false, non_inline: false }]
        }
        .validate()
        .is_err()
    );
}

#[test]
fn policy_name_qualifies_only_unqualified_displays() {
    let ns = vec![b"legacy".to_vec()];
    assert_eq!(policy_name("f()", &ns), "legacy::f()");
    assert_eq!(policy_name("legacy::f()", &ns), "legacy::f()");
    // A `::` inside the parameter list does not count as a qualifier.
    assert_eq!(policy_name("f(std::string)", &ns), "legacy::f(std::string)");
    assert_eq!(policy_name("S", &[b"legacy".to_vec(), b"v1".to_vec()]), "legacy::v1::S");
    assert_eq!(policy_name("f()", &[]), "f()");
    // Fix round 6 (N-F1): a `::` inside template arguments is no qualifier, nor is
    // an operator's symbol a bracket.
    let z = "Z<int type-parameter-0-0::*>";
    assert_eq!(policy_name(z, &ns), "legacy::Z<int type-parameter-0-0::*>");
    assert_eq!(policy_name("legacy::Z<int Q::*>", &ns), "legacy::Z<int Q::*>");
    assert_eq!(policy_name("sub::Z<int Q::*>", &ns), "sub::Z<int Q::*>");
    assert_eq!(policy_name("P<std::string>", &ns), "legacy::P<std::string>");
    assert_eq!(policy_name("FP<int (*)(a::B)>", &ns), "legacy::FP<int (*)(a::B)>");
    assert_eq!(policy_name("f<a::B>(c::D)", &ns), "legacy::f<a::B>(c::D)");
    assert_eq!(policy_name("operator<(a::B, a::B)", &ns), "legacy::operator<(a::B, a::B)");
    assert_eq!(policy_name("operator<<<a::B>(a::B)", &ns), "legacy::operator<<<a::B>(a::B)");
    assert_eq!(policy_name("operator->*(a::B)", &ns), "legacy::operator->*(a::B)");
    assert_eq!(policy_name("operator()(a::B)", &ns), "legacy::operator()(a::B)");
    assert_eq!(policy_name("legacy::operator>(a::B)", &ns), "legacy::operator>(a::B)");
}

/// WP-193 packages K2 and K3: kind 33 (`ReadingFact`, role rows from K3) and the
/// opening's name range (`spec/migrate.md` §2.2 kinds 3 and 33): round trips and
/// reader guards, and the K2 payload rejected.
#[test]
#[allow(clippy::too_many_lines, reason = "one guard per reader rule of kind 33, listed together")]
fn reading_fact_and_opening_name_round_trip_and_guards() {
    let role = |open: u64, component: (u64, u64), path: u64| OpeningRole {
        open,
        component,
        path,
        name: Some((open + 10, open + 16)),
        spelled: true,
        inline: false,
        in_included_root: false,
        under_from: false,
        complete: None,
    };
    let rf = ReadingFact {
        paths: vec![vec![b"legacy".to_vec()], vec![b"legacy".to_vec(), b"a".to_vec()]],
        probed_only: false,
        instances: vec![
            ReadInstance {
                opaque: false,
                skipped: vec![(10, 20), (20, 25), (300, 4000)],
                roles: vec![
                    role(0, (0, 2), 0),
                    role(0, (1, 2), 1),
                    // Two rows of one offset and component are kept (an offset
                    // two declarations share).
                    OpeningRole {
                        name: None,
                        spelled: false,
                        complete: Some(RoleGap::OffsetShared),
                        ..role(26, (0, 1), 0)
                    },
                    OpeningRole {
                        spelled: false,
                        inline: true,
                        in_included_root: true,
                        under_from: true,
                        ..role(26, (0, 1), 0)
                    },
                    role(5000, (0, 1), 1),
                ],
            },
            ReadInstance { opaque: true, ..ReadInstance::default() },
            ReadInstance::default(),
        ],
    };
    rf.validate().unwrap();
    let row = rf.into_row();
    assert_eq!(row.kind, FACT_KIND_READING);
    assert_eq!(ReadingFact::from_bytes(&row.payload).unwrap(), rf);
    let blob = FactBlob::new(b"/src/a.h".to_vec(), vec![row]);
    let back = FactBlob::from_bytes(&blob.to_bytes()).unwrap();
    assert_eq!(ReadingFact::from_bytes(back.row(FACT_KIND_READING).unwrap()).unwrap(), rf);
    // Every gap code round-trips.
    for code in 1..=8u8 {
        let gap = RoleGap::from_code(code).unwrap();
        assert_eq!(gap.code(), code);
        let one = ReadingFact {
            paths: vec![vec![b"legacy".to_vec()]],
            probed_only: false,
            instances: vec![ReadInstance {
                roles: vec![OpeningRole { complete: Some(gap), ..role(4, (0, 1), 0) }],
                ..ReadInstance::default()
            }],
        };
        assert_eq!(ReadingFact::from_bytes(&one.to_bytes()).unwrap(), one);
    }
    assert!(RoleGap::from_code(0).is_none() && RoleGap::from_code(9).is_none());
    // A probed-only file has no instance.
    let probed = ReadingFact { probed_only: true, ..ReadingFact::default() };
    assert_eq!(ReadingFact::from_bytes(&probed.to_bytes()).unwrap(), probed);

    // `lexes` and `roles_at`.
    let r = &rf.instances[0];
    assert!(!r.lexes(10, 20) && !r.lexes(12, 18) && !r.lexes(300, 4000));
    assert!(r.lexes(10, 21) && r.lexes(15, 25) && r.lexes(0, 5) && r.lexes(4000, 4001));
    assert!(rf.instances[1].lexes(10, 20), "an opaque reading lexes everything");
    assert_eq!(r.roles_at(0).len(), 2);
    assert_eq!(r.roles_at(26).len(), 2);
    assert!(r.roles_at(1).is_empty() && r.roles_at(6000).is_empty());
    assert_eq!(rf.path_of(&r.roles_at(5000)[0]), &[b"legacy".to_vec(), b"a".to_vec()][..]);

    // Invariants of a value built in memory.
    let paths = vec![vec![b"legacy".to_vec()]];
    let bad = |r: ReadInstance| {
        ReadingFact { paths: paths.clone(), probed_only: false, instances: vec![r] }
            .validate()
            .unwrap_err()
    };
    assert_eq!(
        ReadingFact::default().validate().unwrap_err(),
        "ReadingFact has no instance and is not probed only, or both"
    );
    assert_eq!(
        ReadingFact { probed_only: true, ..rf.clone() }.validate().unwrap_err(),
        "ReadingFact has no instance and is not probed only, or both"
    );
    assert_eq!(
        ReadingFact { paths: vec![paths[0].clone(), paths[0].clone()], ..probed.clone() }
            .validate()
            .unwrap_err(),
        "ReadingFact paths are not strictly ascending"
    );
    assert_eq!(
        bad(ReadInstance {
            opaque: true,
            roles: vec![role(1, (0, 1), 0)],
            ..ReadInstance::default()
        }),
        "ReadInstance is opaque and records something"
    );
    assert_eq!(
        bad(ReadInstance { skipped: vec![(5, 5)], ..ReadInstance::default() }),
        "ReadInstance skipped group is empty"
    );
    assert_eq!(
        bad(ReadInstance { skipped: vec![(5, 10), (8, 12)], ..ReadInstance::default() }),
        "ReadInstance skipped groups are not ascending and disjoint"
    );
    assert_eq!(
        bad(ReadInstance {
            roles: vec![role(4, (0, 1), 0), role(3, (0, 1), 0)],
            ..ReadInstance::default()
        }),
        "ReadInstance roles are not ascending"
    );
    assert_eq!(
        bad(ReadInstance { roles: vec![role(4, (1, 1), 0)], ..ReadInstance::default() }),
        "OpeningRole component index is not below its count"
    );
    assert_eq!(
        bad(ReadInstance { roles: vec![role(4, (0, 1), 1)], ..ReadInstance::default() }),
        "OpeningRole path index is out of range"
    );
    assert_eq!(
        bad(ReadInstance {
            roles: vec![OpeningRole { name: Some((9, 8)), ..role(4, (0, 1), 0) }],
            ..ReadInstance::default()
        }),
        "OpeningRole name range is reversed"
    );
    assert_eq!(
        bad(ReadInstance {
            roles: vec![OpeningRole { name: None, ..role(4, (0, 1), 0) }],
            ..ReadInstance::default()
        }),
        "OpeningRole is spelled with no name"
    );

    // Reader guards. The K2 payload (a count of instances first, no version) is
    // rejected, as is any other version.
    let malformed = |e: &Encoder| ReadingFact::from_bytes(e.as_bytes()).unwrap_err().kind;
    let mut k2 = Encoder::new();
    k2.count(1).u8(0).count(0).count(1).uv(0).count(0);
    assert_eq!(malformed(&k2), ErrorKind::Malformed);
    let mut e = Encoder::new();
    e.u8(0).uv(1).count(0).bool(false).count(1).u8(0).count(0).count(0);
    assert_eq!(malformed(&e), ErrorKind::Malformed);
    // The version-2 header with a well-formed body decodes.
    let ok = |f: &dyn Fn(&mut Encoder)| {
        let mut e = Encoder::new();
        e.u8(0).uv(2).count(1).count(1).bytes(b"legacy").bool(false).count(1).u8(0).count(0);
        f(&mut e);
        e
    };
    let good = ok(&|e| {
        e.count(1).uv(4).uv(0).uv(1).uv(0).u8(1).uv(10).uv(6).u8(1).u8(0);
    });
    ReadingFact::from_bytes(good.as_bytes()).unwrap();
    // An unknown name tag, unknown flag bits, an unknown gap code, a path index
    // out of range, a spelled row with no name, trailing bytes.
    for body in [
        &(|e: &mut Encoder| {
            e.count(1).uv(4).uv(0).uv(1).uv(0).u8(2).u8(1).u8(0);
        }) as &dyn Fn(&mut Encoder),
        &|e| {
            e.count(1).uv(4).uv(0).uv(1).uv(0).u8(1).uv(10).uv(6).u8(0x10).u8(0);
        },
        &|e| {
            e.count(1).uv(4).uv(0).uv(1).uv(0).u8(1).uv(10).uv(6).u8(1).u8(9);
        },
        &|e| {
            e.count(1).uv(4).uv(0).uv(1).uv(1).u8(1).uv(10).uv(6).u8(1).u8(0);
        },
        &|e| {
            e.count(1).uv(4).uv(0).uv(1).uv(0).u8(0).u8(1).u8(0);
        },
        &|e| {
            e.count(1).uv(4).uv(0).uv(1).uv(0).u8(1).uv(10).uv(6).u8(1).u8(0).u8(9);
        },
    ] {
        assert_eq!(malformed(&ok(body)), ErrorKind::Malformed);
    }
    // A bad boolean, an empty group, an opaque instance with a list.
    let mut e = Encoder::new();
    e.u8(0).uv(2).count(0).bool(false).count(1).u8(2).count(0).count(0);
    assert_eq!(malformed(&e), ErrorKind::Malformed);
    let mut e = Encoder::new();
    e.u8(0).uv(2).count(0).bool(false).count(1).u8(0).count(1).uv(4).uv(0).count(0);
    assert_eq!(malformed(&e), ErrorKind::Malformed);
    let mut e = Encoder::new();
    e.u8(0).uv(2).count(0).bool(false).count(1).u8(1).count(1).uv(4).uv(1).count(0);
    assert_eq!(malformed(&e), ErrorKind::Malformed);

    // The opening's name: flags bit 2 and two offsets after `close_offset`; two
    // entries of one offset and view with different names are both kept.
    let op = |name: Option<(u64, u64)>| NamespaceOpening {
        macro_placements: Vec::new(),
        namespace_path: vec![b"legacy".to_vec()],
        is_inline: false,
        owned_macro: false,
        open_offset: 0,
        body_lo: 18,
        body_hi: 60,
        close_offset: 61,
        name,
        members: vec![MemberUnit { lo: 20, hi: 35, key: d(1) }],
        barriers: Vec::new(),
        has_skipped_group: false,
        in_included_root: false,
        unkeyed: Vec::new(),
        unnamed: Vec::new(),
    };
    let mem = MembersFact {
        outside: Vec::new(),
        openings: vec![op(None), op(Some((10, 16))), op(Some((11, 17)))],
    };
    mem.validate().unwrap();
    let bytes = mem.into_row().payload;
    assert_eq!(MembersFact::from_bytes(&bytes).unwrap(), mem);
    let reversed = MembersFact { outside: Vec::new(), openings: vec![op(Some((16, 10)))] };
    assert!(reversed.validate().is_err());
    // A flags byte with bit 4 set is malformed; bit 2 reads the name; bit 3 reads unnamed units.
    let one =
        MembersFact { outside: Vec::new(), openings: vec![op(Some((10, 16)))] }.into_row().payload;
    // count(openings)=1, count(path)=1, bytes("legacy") = 1 + 6, then the flags byte.
    let flags_at = 1 + 1 + 1 + 6;
    assert_eq!(one[flags_at], 4);
    let mut bad_flags = one.clone();
    bad_flags[flags_at] = 16 | 4;
    assert_eq!(MembersFact::from_bytes(&bad_flags).unwrap_err().kind, ErrorKind::Malformed);
    // Bit 3 set with empty unnamed list (reads `outside`'s 0 count) is malformed.
    let mut empty_unnamed = one.clone();
    empty_unnamed[flags_at] = 8 | 4;
    assert_eq!(MembersFact::from_bytes(&empty_unnamed).unwrap_err().kind, ErrorKind::Malformed);
    // Round-trip an opening with unnamed units (WP-232), and check truncation.
    let with_unnamed = MembersFact {
        outside: Vec::new(),
        openings: vec![NamespaceOpening {
            unnamed: vec![
                UnnamedUnit {
                    lo: 20,
                    hi: 35,
                    key: d(77),
                    flags: UnnamedUnit::USING_DIRECTIVE,
                    scope: None,
                },
                UnnamedUnit {
                    lo: 20,
                    hi: 35,
                    key: d(78),
                    flags: UnnamedUnit::TU_LOCAL,
                    scope: None,
                },
            ],
            ..op(Some((10, 16)))
        }],
    };
    with_unnamed.validate().unwrap();
    let u_bytes = with_unnamed.into_row().payload;
    assert_eq!(u_bytes[flags_at], 8 | 4);
    assert_eq!(MembersFact::from_bytes(&u_bytes).unwrap(), with_unnamed);
    assert_eq!(
        MembersFact::from_bytes(&u_bytes[..u_bytes.len() - 4]).unwrap_err().kind,
        ErrorKind::Truncated
    );
    // Design 232r §6.2: an unnamed unit's flags byte with a bit above 1 set is
    // malformed (the last unit's flags byte precedes `outside`'s count), and two units
    // equal in `(lo, hi, key)` are malformed whatever their flags.
    let flags_byte = u_bytes.len() - 2;
    assert_eq!(u_bytes[flags_byte], UnnamedUnit::TU_LOCAL);
    for bad in [4u8, 0x80, 0xff] {
        let mut b = u_bytes.clone();
        b[flags_byte] = bad;
        assert_eq!(MembersFact::from_bytes(&b).unwrap_err().kind, ErrorKind::Malformed, "{bad}");
    }
    let bad_unit = |flags: u8| MembersFact {
        outside: Vec::new(),
        openings: vec![NamespaceOpening {
            unnamed: vec![UnnamedUnit { lo: 20, hi: 35, key: d(77), flags, scope: None }],
            ..op(Some((10, 16)))
        }],
    };
    assert!(bad_unit(4).validate().is_err());
    bad_unit(3).validate().unwrap();
    let twice = MembersFact {
        outside: Vec::new(),
        openings: vec![NamespaceOpening {
            unnamed: vec![
                UnnamedUnit { lo: 20, hi: 35, key: d(77), flags: 0, scope: None },
                UnnamedUnit {
                    lo: 20,
                    hi: 35,
                    key: d(77),
                    flags: UnnamedUnit::TU_LOCAL,
                    scope: None,
                },
            ],
            ..op(Some((10, 16)))
        }],
    };
    assert!(twice.validate().is_err());
    // The same on the wire: the second unit's key rewritten to the first's.
    let (k77, k78) = (d(77), d(78));
    let at = u_bytes
        .windows(k78.as_bytes().len())
        .rposition(|w| w == k78.as_bytes())
        .expect("second key on the wire");
    let mut same = u_bytes.clone();
    same[at..at + k77.as_bytes().len()].copy_from_slice(k77.as_bytes());
    assert_eq!(MembersFact::from_bytes(&same).unwrap_err().kind, ErrorKind::Malformed);
}

/// WP-988 (`spec/landed/migrate/WP-988.md`): a TU-local unnamed unit that an included
/// header writes stores that header's path after a flags byte with bit 2 set, and its
/// unit id is made with it. A unit without one has the bytes it had.
#[test]
fn an_unnamed_unit_stores_the_file_that_scopes_its_id() {
    let unit = |key: u8, flags: u8, scope: Option<&str>| UnnamedUnit {
        lo: 20,
        hi: 35,
        key: d(key),
        flags,
        scope: scope.map(|file| file.as_bytes().to_vec()),
    };
    let opening = NamespaceOpening {
        macro_placements: Vec::new(),
        namespace_path: vec![b"legacy".to_vec()],
        is_inline: false,
        owned_macro: false,
        open_offset: 0,
        body_lo: 18,
        body_hi: 60,
        close_offset: 61,
        name: None,
        members: vec![MemberUnit { lo: 20, hi: 35, key: d(1) }],
        barriers: Vec::new(),
        has_skipped_group: false,
        in_included_root: false,
        unkeyed: Vec::new(),
        unnamed: Vec::new(),
    };
    let fact = |unnamed: Vec<UnnamedUnit>| MembersFact {
        outside: Vec::new(),
        openings: vec![NamespaceOpening { unnamed, ..opening.clone() }],
    };
    let local = UnnamedUnit::TU_LOCAL;
    let plain = fact(vec![unit(77, local, None)]);
    let scoped = fact(vec![unit(77, local, Some("/t/p.h"))]);
    // One key at one span with several files: several units.
    let several = [None, Some("/t/p.h"), Some("/t/q.h")];
    let several = fact(several.map(|scope| unit(77, local, scope)).to_vec());
    for fact in [&plain, &scoped, &several] {
        fact.validate().unwrap();
        assert_eq!(MembersFact::from_bytes(&fact.clone().into_row().payload).as_ref(), Ok(fact));
    }

    let bytes = scoped.into_row().payload;
    let at = bytes.windows(6).position(|w| w == b"/t/p.h").unwrap() - 2;
    assert_eq!(bytes[at..at + 2], [local | 4, 6]);
    let plain = plain.into_row().payload;
    assert_eq!(plain[at], local);
    assert_eq!(
        [&bytes[..at], &bytes[at + 8..]].concat(),
        [&plain[..at], &plain[at + 1..]].concat()
    );

    let malformed = |bytes: &[u8], at: &str| {
        assert_eq!(MembersFact::from_bytes(bytes).unwrap_err().kind, ErrorKind::Malformed, "{at}");
    };
    let mut raw = bytes.clone();
    raw[at] = 4;
    malformed(&raw, "a file on a unit that is not TU-local");
    let mut raw = bytes;
    raw[at + 2] = b'x';
    malformed(&raw, "no canonical path");
    for (bad, at) in [
        (vec![unit(77, 0, Some("/t/p.h"))], "a file on a unit that is not TU-local"),
        (vec![unit(77, local, Some("p.h"))], "no canonical path"),
        (vec![unit(77, local, Some("/t/q.h")), unit(77, local, Some("/t/p.h"))], "order"),
        (vec![unit(77, local, None), unit(77, local | 1, Some("/t/p.h"))], "two sets of flags"),
    ] {
        assert!(fact(bad).validate().is_err(), "{at}");
    }

    let own = b"/t/a.cpp";
    assert_eq!(unit(77, 0, None).unit_id(own), d(77));
    assert_eq!(unit(77, 0, None).scope_file(own), None);
    assert_eq!(unit(77, local, None).unit_id(own), local_unit_key(&d(77), own));
    assert_eq!(unit(77, local, Some("/t/p.h")).unit_id(own), local_unit_key(&d(77), b"/t/p.h"));
    assert_eq!(unit(77, local, Some("/t/p.h")).scope_file(own), Some(&b"/t/p.h"[..]));
}

#[test]
fn own_g_ownership_rebuilt_opening_wire_and_s1g_reason() {
    let desig = Designator {
        scope: vec![ScopeSeg::named(b"legacy".to_vec(), false)],
        name: Name::Identifier(b"DisableABI".to_vec()),
        spelling: b"DisableABI".to_vec(),
        how: DesignatorHow::Declared,
    };
    let fact = OwnershipFact {
        entities: vec![OwnershipEntry {
            key: d(1),
            kind: KeyKind::Variable,
            dependency: false,
            rebuilt_opening: true,
            is_unit: true,
            unit: None,
            designator: Some(desig),
            designator_known: true,
            name: "legacy::DisableABI".to_owned(),
            namespace_path: vec![b"legacy".to_vec()],
        }],
        local: vec![OwnershipEntry {
            key: d(2),
            kind: KeyKind::Function,
            dependency: false,
            rebuilt_opening: true,
            is_unit: true,
            unit: None,
            designator: None,
            designator_known: true,
            name: "legacy::local_gen()".to_owned(),
            namespace_path: vec![b"legacy".to_vec()],
        }],
    };
    fact.validate().unwrap();
    let bytes = fact.to_bytes();
    assert_eq!(OwnershipFact::from_bytes(&bytes).unwrap(), fact);

    // `dependency && rebuilt_opening` is invalid both in-memory and on the wire (flags = 33).
    let mut bad = fact.clone();
    bad.entities[0].dependency = true;
    assert!(bad.validate().is_err());

    let mut e = Encoder::new();
    e.count(1).digest(&d(1)).uv(KeyKind::Class.code()).u8(33).str("legacy::Bad").count(0).count(0);
    assert_eq!(OwnershipFact::from_bytes(e.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // Bit 6 (64) is reserved and rejected.
    let mut e64 = Encoder::new();
    e64.count(1)
        .digest(&d(1))
        .uv(KeyKind::Class.code())
        .u8(64)
        .str("legacy::Bad")
        .count(0)
        .count(0);
    assert_eq!(OwnershipFact::from_bytes(e64.as_bytes()).unwrap_err().kind, ErrorKind::Malformed);

    // Old blob (bit 5 = 0) decodes `rebuilt_opening: false`.
    let mut old = Encoder::new();
    old.count(1)
        .digest(&d(1))
        .uv(KeyKind::Class.code())
        .u8(16)
        .str("legacy::Old")
        .count(0)
        .count(0);
    let decoded = OwnershipFact::from_bytes(old.as_bytes()).unwrap();
    assert!(!decoded.entities[0].rebuilt_opening);

    // The generated-root, physical-friend and frozen reasons preserve wire order.
    assert_eq!(StayReason::S1gGenerated.code(), 8);
    assert_eq!(StayReason::from_code(8), Some(StayReason::S1gGenerated));
    assert_eq!(StayReason::PhysicalFriend.code(), 9);
    assert_eq!(StayReason::from_code(9), Some(StayReason::PhysicalFriend));
    assert_eq!(StayReason::S8Frozen.code(), 10);
    assert_eq!(StayReason::from_code(10), Some(StayReason::S8Frozen));
    assert_eq!(StayReason::from_code(11), None);
    let stay = StaySetPart {
        entries: vec![StayEntry {
            key: d(1),
            reasons: vec![
                StayReason::S1gGenerated,
                StayReason::PhysicalFriend,
                StayReason::S8Frozen,
            ],
        }],
        kept: vec![d(1)],
        local_kept: Vec::new(),
    };
    stay.validate().unwrap();
    let sbytes = stay.to_bytes();
    assert_eq!(StaySetPart::from_bytes(&sbytes).unwrap(), stay);
}

// ---------------------------------------------------------------------------
// Policy directive `only` (`spec/migrate.md` §7)

/// §7: `only` takes the target forms of `stay` (`<namespace>::*`, a name, `@<hex>`),
/// canonicalised the same way; entries sort by `(kind, target)` with `only` (code 4)
/// after every other kind, so a policy without `only` keeps its order and encoding.
#[test]
fn policy_only_parse_validate_and_canonical_order() {
    let h = "0123456789abcdef";
    let text = format!(
        "only ::legacy::sys::*   # nested namespace\n\
         stay legacy::sys::Keep\n\
         only legacy::f(int *)\n\
         only @{h}\n\
         adl-hook swap\n"
    );
    let p = Policy::parse(&text).unwrap();
    assert_eq!(
        p.entries,
        vec![
            PolicyEntry { kind: PolicyKind::Stay, target: "legacy::sys::Keep".to_owned() },
            PolicyEntry { kind: PolicyKind::AdlHook, target: "swap".to_owned() },
            PolicyEntry { kind: PolicyKind::Only, target: format!("@{h}") },
            PolicyEntry { kind: PolicyKind::Only, target: "legacy::f(int *)".to_owned() },
            PolicyEntry { kind: PolicyKind::Only, target: "legacy::sys::*".to_owned() },
        ]
    );
    assert!(p.validate().is_ok());
    assert_eq!(
        p.to_string(),
        format!(
            "stay legacy::sys::Keep\nadl-hook swap\nonly @{h}\nonly legacy::f(int *)\n\
             only legacy::sys::*\n"
        )
    );
    assert_eq!(Policy::parse(&p.to_string()).unwrap(), p);
    assert_eq!(PolicyKind::Only.code(), 4);
    assert_eq!(PolicyKind::from_code(4), Some(PolicyKind::Only));
    assert_eq!(PolicyKind::from_code(5), None);
    assert_eq!(PolicyKind::Only.directive(), "only");
    assert_eq!(PolicyKind::Only.name(), "only");

    // The same unit in `stay` and `only` is two entries (`stay` wins in the fold);
    // the same `only` twice is a duplicate.
    assert_eq!(Policy::parse("stay legacy::A\nonly legacy::A\n").unwrap().entries.len(), 2);
    let e = Policy::parse("only legacy::sys::*\nonly ::legacy::sys::*\n").unwrap_err();
    assert_eq!(e.line, 2);
    assert!(e.message.contains("duplicate policy entry `only legacy::sys::*`"), "{e}");
    // Missing target, a wildcard over a path that is not plain identifiers, and a
    // directive that only looks like `only`.
    assert_eq!(
        Policy::parse("only\n").unwrap_err().message,
        "directive `only` is missing a target"
    );
    assert_eq!(Policy::parse("\nonly legacy::C<int>::*\n").unwrap_err().line, 2);
    assert_eq!(
        Policy::parse("only-namespace legacy::sys\n").unwrap_err().to_string(),
        "policy: only-namespace legacy::sys: unknown entry"
    );
    // `moves` and `adl-hook` still take no wildcard; the message names both forms.
    let e = Policy::parse("moves legacy::sys::*\n").unwrap_err();
    assert_eq!(
        e.message,
        "wildcard `*` is only supported as `stay <namespace>::*` or `only <namespace>::*`"
    );

    // `validate` (the basis decoders' guard) accepts an `only` wildcard and key, and
    // refuses an `only` entry out of order.
    let out_of_order = Policy {
        entries: vec![
            PolicyEntry { kind: PolicyKind::Only, target: "legacy::sys::*".to_owned() },
            PolicyEntry { kind: PolicyKind::Stay, target: "legacy::A".to_owned() },
        ],
    };
    assert_eq!(out_of_order.validate().unwrap_err().0, 1);
    let bad_wild = Policy {
        entries: vec![PolicyEntry {
            kind: PolicyKind::Only,
            target: "legacy::C<int>::*".to_owned(),
        }],
    };
    assert_eq!(bad_wild.validate().unwrap_err(), (0, "wildcard namespace path is not valid"));

    // The basis root carries `only` entries through bytes and JSON (kind `only`, code 4).
    let root = BasisRoot {
        rule: rule(),
        policy: p.clone(),
        observers: vec![d(0x10)],
        stay_set: d(1),
        residents: d(2),
        pins: d(3),
        files: Vec::new(),
        extensions: Vec::new(),
    };
    let bytes = root.to_bytes();
    assert_eq!(BasisRoot::from_bytes(&bytes).unwrap(), root);
    assert_eq!(BasisRoot::from_json(&root.to_json()).unwrap(), root);
    let text = dump(&bytes).unwrap();
    assert!(text.contains("\"only\""), "{text}");
    let mut without = root.clone();
    without.policy.entries.retain(|e| e.kind != PolicyKind::Only);
    assert_ne!(without.root_digest(), root.root_digest());
}

/// WP-264: basis root extension 34 round-trips, and rejects an empty or
/// unordered set.
#[test]
fn wp264_bringer_holders_round_trip() {
    use slip_model::migrate::BringerHolders;
    let set = BringerHolders { units: vec![Digest([1; 32]), Digest([2; 32])] };
    let bytes = set.to_bytes();
    assert_eq!(BringerHolders::from_bytes(&bytes).unwrap(), set);
    assert!(set.contains(&Digest([2; 32])) && !set.contains(&Digest([3; 32])));
    let mut e = Encoder::new();
    e.count(2).digest(&Digest([2; 32])).digest(&Digest([1; 32]));
    assert!(BringerHolders::from_bytes(&e.into_bytes()).is_err());
    let mut e = Encoder::new();
    e.count(0);
    assert!(BringerHolders::from_bytes(&e.into_bytes()).is_err());
}

#[test]
fn wp468_token_outside_replacement_list_is_malformed() {
    use slip_model::migrate::body::{BodyUse, Delivery};
    use std::collections::BTreeSet;

    fn row(replacement: (u64, u64)) -> BodyUse {
        BodyUse {
            lo: 20,
            hi: 26,
            replacement,
            name: "DECL".into(),
            invocation: b"/src/a.cpp".to_vec(),
            offset: 8,
            line: 2,
            column: 1,
            names: BTreeSet::new(),
            delivery: Delivery::Opening(BTreeSet::new()),
        }
    }

    for bounds in [(10, 40), (20, 26), (20, 40), (10, 26)] {
        let fact = BodyUse::row(&BTreeSet::from([row(bounds)]));
        assert_eq!(BodyUse::read(&fact.payload).unwrap(), vec![row(bounds)]);
    }
    for bounds in [(21, 40), (10, 25)] {
        let fact = BodyUse::row(&BTreeSet::from([row(bounds)]));
        let err = BodyUse::read(&fact.payload).expect_err("token outside replacement list");
        assert_eq!(err.kind, ErrorKind::Malformed);
        assert_eq!(err.what, "token outside replacement list");
    }
}

/// A row of kind 37 with the third list of WP-780, and the same row in the layout
/// before it. Neither reader takes the other's row for its own.
#[test]
fn odr_uses_rows_with_and_without_the_class_allocation_list_refuse_each_other() {
    let used = |n: u8| OdrUsed { key: d(n), name: format!("legacy::M::m{n}") };
    for (uses, unknown, class_allocation) in [
        (vec![used(1), used(2)], vec![d(3)], vec![d(2)]),
        (vec![used(1), used(2)], vec![], vec![d(1), d(2)]),
        (vec![used(1)], vec![], vec![]),
        (vec![], vec![d(3)], vec![]),
        (vec![], vec![], vec![]),
    ] {
        let mut before = Encoder::new();
        before.count(uses.len());
        for entry in &uses {
            before.digest(&entry.key).str(&entry.name);
        }
        before.count(unknown.len());
        for key in &unknown {
            before.digest(key);
        }
        let before = before.into_bytes();
        let fact = OdrUsesFact { used: uses, unknown, class_allocation };
        let row = fact.into_row();
        assert_eq!(OdrUsesFact::from_bytes(&row.payload).unwrap(), fact);
        assert!(row.payload.starts_with(&before));

        // The row of before, read now.
        assert_eq!(OdrUsesFact::from_bytes(&before).unwrap_err().kind, ErrorKind::Truncated);

        // The row of now, read as before: two lists and the end.
        let mut reader = Decoder::new(&row.payload);
        for _ in 0..reader.count().unwrap() {
            reader.digest().unwrap();
            reader.str().unwrap();
        }
        for _ in 0..reader.count().unwrap() {
            reader.digest().unwrap();
        }
        assert_eq!(reader.finish().unwrap_err().kind, ErrorKind::Malformed);
    }
}

/// The third list names used keys only, each once and in order.
#[test]
fn odr_uses_class_allocation_keys_are_used_keys_in_order() {
    let used: Vec<_> =
        [1, 2].map(|n| OdrUsed { key: d(n), name: format!("legacy::M::m{n}") }).into();
    for bad in [vec![d(3)], vec![d(4)], vec![d(2), d(1)], vec![d(1), d(1)]] {
        let fact = OdrUsesFact { used: used.clone(), unknown: vec![d(3)], class_allocation: bad };
        let read = OdrUsesFact::from_bytes(&fact.into_row().payload);
        assert_eq!(read.unwrap_err().kind, ErrorKind::Malformed);
    }
}

/// `spec/landed/migrate/WP-952.md` §1: the lines that are no policy, and the policy
/// that is left without them.
#[test]
fn wp952_a_steps_file_is_a_policy_and_what_was_decided_besides() {
    let policy = "# why\n\n\nstay legacy::A\n\nmoves legacy::A::f\n";
    let text = "# why\nrename ::legacy::T Told class # done\n\
                waive 0123456789abcdef 01234567 \"equal # code\" # seen\nstay legacy::A\n\
                accept-change fedcba9876543210 0123456789 \" by them \"\nmoves legacy::A::f\n";
    let steps = Steps::parse(text).unwrap();
    assert_eq!(steps.policy, Policy::parse(policy).unwrap());
    let [rename] = &steps.renames[..] else { panic!("{steps:?}") };
    assert_eq!((rename.line, &*rename.from, &*rename.to), (2, "legacy::T", "Told"));
    assert_eq!(rename.kind, Some(RenameKind::Class));
    let said: Vec<_> = steps
        .waivers
        .iter()
        .map(|w| (w.line, w.directive(), &*w.id, &*w.evidence, &*w.reason))
        .collect();
    let want = [
        (3, "waive", "0123456789abcdef", "01234567", "equal # code"),
        (5, "accept-change", "fedcba9876543210", "0123456789", "by them"),
    ];
    assert_eq!(said, want);
    assert_eq!(Steps::parse(policy).unwrap().policy, Policy::parse(policy).unwrap());
    // An error of the policy has the number of its line in the whole file.
    assert_eq!(Steps::parse(&format!("{text}stay\n")).unwrap_err().line, 7);
}

/// §1: every line that is not of the form is refused with its number.
#[test]
fn wp952_a_line_of_another_form_is_refused() {
    let waive = "waive 0123456789abcdef 01234567 \"why\"";
    for (line, why) in [
        ("rename legacy::T", "needs `<qualified> <identifier> [kind]`"),
        ("rename legacy::T U class more", "needs `<qualified> <identifier> [kind]`"),
        ("rename legacy::T a::U", "the new name is one identifier"),
        ("rename legacy::T T", "to its own name"),
        ("rename legacy::T U struct", "the kind is `class`, `function`, `variable` or `namespace`"),
        ("waive 0123456789abcdef 01234567", "needs `<id> <evidence> \"<reason>\"`"),
        ("waive 0123456789abcdef \"why\"", "needs `<id> <evidence> \"<reason>\"`"),
        ("waive 0123456789abcdef 01234567 \"why", "needs `<id> <evidence> \"<reason>\"`"),
        ("waive 0123456789abcdef 01234567 \"\"", "needs a reason that is not empty"),
        ("accept-change 0123456789abcdef 01234567 \" \"", "needs a reason that is not empty"),
        ("waive 0123456789abcde 01234567 \"why\"", "the 16 lower-case hexadecimal digits"),
        ("waive 0123456789ABCDEF 01234567 \"why\"", "the 16 lower-case hexadecimal digits"),
        ("waive 0123456789abcdef 0123456 \"why\"", "8 to 64 lower-case hexadecimal digits"),
        ("waive 0123456789abcdef 01234567 \"why\" not", "after its reason"),
        ("waive 0123456789abcdef 01234567 \"a\u{7}\"", "a control character"),
    ] {
        let error = Steps::parse(&format!("\n{line}\n")).unwrap_err();
        assert!(error.line == 2 && error.message.contains(why), "{line}: {error:?}");
    }
    for (second, why) in [
        (waive.replace("why", "again"), "a second line for the item"),
        (waive.replace("waive", "accept-change"), "a second line for the item"),
    ] {
        let error = Steps::parse(&format!("{waive}\n{second}\n")).unwrap_err();
        assert!(error.line == 2 && error.message.contains(why), "{second}: {error:?}");
    }
    let error = Steps::parse("rename a::T U\nrename a::T V\n").unwrap_err();
    assert!(error.message.contains("a second `rename` of `a::T`"), "{error:?}");
}

/// `spec/landed/migrate/WP-963.md` §1: the line is no policy, and a file has one.
#[test]
fn wp963_a_steps_file_has_one_line_for_the_class() {
    let text = "stay legacy::A\n  waive-class  name-text \" the log # names \" # seen\n";
    let steps = Steps::parse(text).unwrap();
    assert_eq!(steps.policy, Policy::parse("stay legacy::A\n").unwrap());
    let class = steps.name_text.unwrap();
    assert_eq!((class.line, &*class.reason), (2, "the log # names"));
    assert!(steps.renames.is_empty() && steps.waivers.is_empty());
    assert_eq!(Steps::parse("stay legacy::A\n").unwrap().name_text, None);
    for (line, why) in [
        ("waive-class", "needs `name-text \"<reason>\"`"),
        ("waive-class \"why\"", "needs `name-text \"<reason>\"`"),
        ("waive-class name-text", "needs `name-text \"<reason>\"`"),
        ("waive-class name-text more \"why\"", "needs `name-text \"<reason>\"`"),
        ("waive-class name-text \"\"", "needs a reason that is not empty"),
        ("waive-class name-text \" \"", "needs a reason that is not empty"),
        ("waive-class name-text \"why\" not", "after its reason"),
        ("waive-class position \"why\"", "of `position`: the one class is `name-text`"),
        ("waive-class spelled-text \"why\"", "of `spelled-text`: the one class is"),
    ] {
        let error = Steps::parse(&format!("\n{line}\n")).unwrap_err();
        assert!(error.line == 2 && error.message.contains(why), "{line}: {error:?}");
    }
    let error = Steps::parse(&format!("{text}waive-class name-text \"again\"\n")).unwrap_err();
    assert!(error.line == 3 && error.message.contains("a second `waive-class name-text`"));
}
