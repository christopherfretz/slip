# SupportTests namespace image lookup pins

The D-2a OFF run planned 1,408 of 3,889 owned units to move. At convergence, 344 final S6 pin keys had `spell_rejected:admit_image_lookup_failed` as their sole first-adoption reason. Another 13 keys had that reason alongside at least one other reason. The later Rule M control moved 1,592 units and had 339 sole-reason keys plus 19 mixed keys. Both runs used Kiln `6c57c29bc`.

| Run | Slip | Archive | Sole reason | Mixed reasons | Total |
| --- | --- | --- | ---: | ---: | ---: |
| D-2a OFF | `6ea71191d` | `probes/208a-support-off-store` | 344 | 13 | 357 |
| Rule M control | `51c5046f3` | `probes/206c-support-store` | 339 | 19 | 358 |

The control contains all 1,827 OFF key and site rows, including their round and availability status. Five `llvm::ms_demangle` keys acquire a second `macro_split_kiln_refused` reason. `llvm::ms_demangle::BackrefContext` adds one mixed key across three new ranges. The matching rows let a typed control observation inform the corresponding historical OFF site analysis. The typed observations retain their control-run provenance.

## Typed SupportTests replay

The Rule M control replay published on `probes/218-replay-out` at
`e1b8c0b2e` matched all 689 observer-round records against their stored
inputs, edits and pins. All 2,065 candidate ranges matched the original
25,478 observer-note incidences. The exact control roster has 1,676
adopting ranges covering 23,316 incidences. Every adopting range had a
typed refusal for each expected observer. The historical roster selects
1,728 adopting or feasible ranges and 23,448 incidences from the same
control replay.

| Typed answer at the adopting ranges | Control sole | Control mixed | Historical sole | Historical mixed |
| --- | ---: | ---: | ---: | ---: |
| `PositionBuiltin` | 192 | 8 | 191 | 7 |
| `NotPlainText` (lookup) | 102 | 4 | 102 | 4 |
| `MacroStateDiffers` | 15 | 6 | 19 | 0 |
| `MacroStateDiffers` + `PositionBuiltin` | 19 | 1 | 19 | 1 |
| `NotPlainText` + `PositionBuiltin` | 0 | 0 | 1 | 1 |
| `MacroStateDiffers` + `NotPlainText` | 0 | 0 | 1 | 0 |
| All three | 11 | 0 | 11 | 0 |
| Total | 339 | 19 | 344 | 13 |

The archival counts alone leave 94 feasible ranges across 18 control
keys. The checked D-1 sidecars prove that 39 of these ranges had a
refusing reader with no judge offer. D-1 cannot defer such a range.
Adding those facts to the archived counts fixes every control range.
The control still has 78 adopting ranges where different readers
returned different classes.

The historical archive does not have its own D-1 sidecars. For its 18
keys with an unresolved effective range, the table transfers typed
answers from the control to the historically feasible ranges. Eleven
have the same `NotPlainText` answer at all feasible ranges. The seven
remaining keys retain the union of observed classes. The historical
key membership and sole or mixed adoption type are exact.

| Name shape in the control | Keys with a witness |
| --- | ---: |
| Expression | 204 |
| Type | 126 |
| Written qualified name | 119 |
| Dependent name | 69 |
| Ordinary lookup route | 55 |
| Template name | 37 |
| Base | 24 |
| ADL route | 22 |
| Dependent call | 20 |
| Route through a using-directive | 20 |
| Using-declaration name | 3 |
| Member initializer | 2 |
| File text | 279 |
| Macro argument | 80 |
| Macro body | 2 |

Shape rows overlap. The trace records the looked-up name independently
from the pinned key. No selected range recorded an operator name or a
using-shadow route. The per-key signatures and shape counts are in
`evidence/218-pin-census/typed`.

## Where the refusal comes from

`spell_rejected:admit_image_lookup_failed` is the string attached by `admit_moved` in `crates/slip_refactor/src/relocate/requalify/spell.rs`. It resolves the proposed namespace path with Kiln's `resolve_ns_path` after introducing the destination namespace and rehoming the first child on the path. The query has yet to look up the terminal declaration. The string identifies the failing namespace projection and loses the typed `NsViewError`.

On a `NotPlainText` error on another opening of the projected child, Slip allows the site to attempt the D-1 ladder. It treats `Unanswerable` the same way. Other structural reasons continue to refuse. D-1 requires a binding key and an independently editable file-tier site, then a common usable spelling from every reader of the file. The first-adoption reason is recorded after judge deferral.

K-2 adds synthetic using declarations to positional lookup. The capsule records a failing namespace projection, whereas K-2 addresses whether named declarations become visible at their proposed points of use. Attribution to K-2 requires a reproducer where the projected using declaration preserves the binding.

## Key reconciliation

The archive stores the exact aggregate first-adoption reason counts in `summary.json`. `pins-explain.N` records the effective per-key site counts and coarse reason sets. The round's EDTS records each refusal range, the keys pinned by that range, and the raw per-site spelling subcode. The raw rows include sites deferred by D-1. Both runs evaluated the pin-adopting rounds before any judge preview and without directive fallback growth. Each round also records its nondeferred spelling counts in the judge pre-pin list.

Constrain each raw refusal to be active or deferred. A macro or an ineligible refusal is active. Retain exactly the effective site count and all coarse classes for each pin key. Match the effective totals per coarse class and spelling subcode. Then retain keys still recorded as explicit S6 pin roots in the final stay ledger, using their first-adopting round. The upper bound after this step contains exactly as many lookup-class keys as the summary on both runs. This determines membership even where the individual site is still ambiguous.

Five lookup-class keys could also have an `anchor_unnamed` pin after local propagation. The global mixed-class count requires two of the five. Of the ten candidate pairs, only the two `llvm::dyn_cast_if_present` keys (`1a814c93f…`, `659c9a65b…`) satisfy the retained evidence on both runs. The three sole-reason keys are `llvm::support::detail::RepeatAdapter`, `llvm::support::detail::PadAdapter`, and `llvm::support::endian::Writer`.

The active ranges put 276 control keys exclusively in file text, 79 exclusively in macro text, and 3 in both. The corresponding OFF counts are 275, 79, and 3. The archives retain a macro marker on the refusal. Exact tier, looked-up name role, and binding routes require the typed replay.

## Guarded reopening with an existing split proof

The reduction in `evidence/218-pin-census/repros/guarded-reopening` puts a guarded, read-only reopening of `legacy::detail` in a header and moves a different opening. The whole-child counterfactual returns `NotPlainText` on the read-only opening. The actual split retains that opening. The call `detail::f` and the type `S` have the same failure in file text and in macro argument text. D-1 post-certifies the file-text pair. The macro-argument pair emits zero offers and pins both keys.

Kiln `RequalSession::with_retained_openings` models this exact split. `respell_admissible_projected` certifies the rooted `::acme::detail` prefix at each site, including the macro argument landings. Clang 19 and GCC accept the before and after sources. The reduction isolates a Slip certificate-consumption gap. Its corpus reach requires replaying the actual planned opening segments, directives and landings per reader.

## Position-dependent builtin with an existing in-place proof

The reduction in `evidence/218-pin-census/repros/position-builtin` has a plain read-only reopening and a token-pasted `marker_8` at a fixed line in the owned file. The old query has an unpositioned generated namespace opening. Kiln correctly returns `PositionBuiltin` because an insertion could change the paste. Slip records this as a structural refusal and offers no D-1 rung. The file-tier call and type both become pins.

The planned declaration move renames the already-entered opening in place. `RequalSession::with_retained_openings` and `respell_admissible_projected` certify both references while the paste stays on its original line. The native Map replay confirms the same typed answers from Slip's current split-session builder and matches the stored inputs, edits, and pins. This is a second fixture for the certificate-consumption gap, at file tier.

## Macro state with an exact edit location

`MacroStateDiffers` says there is an eligible placement epoch with a
different macro state under the requested view. That matters for a
hypothetical cut and paste. It can be irrelevant when the actual plan
changes namespace tokens in place. The `macro-state` reduction makes
the new namespace spelling temporarily macro-defined at a later eligible
epoch. The `macro-state-child` reduction changes the macro used by the
rehomed child after the child closes. Both broad queries return
`MacroStateDiffers`. Both exact retained-opening sessions certify the
rooted call and type, and both post images preserve the original macro
expansions under Clang 19 and GCC.

## Range examples and attribution

| Typed answer | Recorded range | Looked-up spelling |
| --- | --- | --- |
| `PositionBuiltin` | Round 1, `include/llvm/ADT/APInt.h` bytes 15318–15331 | `isPowerOf2_64`, expression in file text |
| `PositionBuiltin` | Round 1, `include/llvm/ADT/DenseMap.h` bytes 2012–2026 | `DebugEpochBase`, base in file text |
| `NotPlainText` | Round 1, `include/llvm/ADT/STLExtras.h` bytes 33588–33607 | `ZipLongestTupleType`, type in file text. Kiln identifies the reopening at `APFloat.h` byte 13750. |
| `NotPlainText` | Round 1, `include/llvm/Support/JSON.h` bytes 12010–12016 | `isUTF8`, expression in a macro argument. Kiln identifies the reopening in the same file at byte 2508. |
| `MacroStateDiffers` | Round 1, `lib/Support/SipHash.cpp` bytes 3288–3304 | `endian::read64le`, expression in file text |
| `MacroStateDiffers` | Round 2, `include/llvm/Demangle/MicrosoftDemangleNodes.h` bytes 7167–7175 | `NodeKind`, type in file text |

The primary evidence identifies three failure classes at the same Slip
query boundary. Each class has a reduced case where the exact
in-place edit already certifies through Kiln. These are demonstrated Slip
certificate-consumption gaps. A case with a real placement change, a
live macro landing without a certificate, or an unmodeled opening or
directive still requires its own proof. The primary census does not
classify every key as releasable. It proves no direct K-2 attribution
and no over-refusal by Kiln for the requested hypothetical placement.
The projection replay checks how often the current exact session is
available and agrees across original refusing readers. The normal
cross-reader edit join and final Verify still determine what can move.

## Five-observer scout

The local scout used `Casting.cpp`, `CommandLineTest.cpp`, `EndianStreamTest.cpp`, `FormatVariadicTest.cpp`, and `Path.cpp` on the same Kiln pin. This selected run changes fold closure. It supplies examples and a check of the existing proof interface. The SupportTests control remains the census population.

The round-4 basis contained 168 explicit S6 pin keys first adopted with the lookup reason in rounds 1–3. All 15 selected observer-round replays matched their original Map input, edit, and pin records. The 168 keys partition into 135 `PositionBuiltin`, 29 `NotPlainText`, and 4 with both kinds across witnesses.

For 24 keys, every recorded refusing reader at every adopting lookup site returned a rooted spelling from the existing exact split session. Those are candidate releases subject to ordinary reader agreement, lexical and macro-fate guards, and Verify. For 64 keys every involved refusal had no available exact split session in that round. Other keys had a mixture of answers, a typed refusal, or an unrecorded projection answer. The lookup-class census alone does not estimate movers.

## Exact SupportTests projection

The projection replay `2b14480e9` matched all 689 original observer-round
records. It returned a common checked spelling for 404 of 1,676
adopting ranges and for every adopting lookup range of 79 keys.
Sixty-eight of those keys had lookup-only pin provenance. The other 11
also had an independent refusal.

| Original refusal signature | Covered | Missing session only | Typed refusal only | Both | Missing trace |
| --- | ---: | ---: | ---: | ---: | ---: |
| `PositionBuiltin` only | 56 | 107 | 21 | 16 | 0 |
| `NotPlainText` only | 5 | 65 | 28 | 7 | 1 |
| `MacroStateDiffers` only | 18 | 3 | 0 | 0 | 0 |
| Mixed | 0 | 28 | 0 | 3 | 0 |
| Total | 79 | 203 | 49 | 26 | 1 |

Of the 229 keys with an unavailable session, 77 had no session at any
adopting range. The other 152 also had a certified or refused query.
The original trace groups all session construction exits together. The
targeted replay selects 18 original observer-rounds, retaining a witness
for every affected key. It records the first session construction gate
and the locations of refused openings.

All 18 selected observer-rounds matched. Fifteen selected readers
report a refused opening and account for 219 selected key witnesses.
Three report a directive edit outside the paired-directive model and
account for ten. There are 25 distinct refused openings and 37 distinct
reader-round/opening pairs. The `BitmaskEnum.h` opening at byte 4035
often co-occurs with other refusals. It is the only refused opening for
two selected readers covering five keys. The test-support `Error.h`
opening at byte 572 is also the only refused opening for selected
readers covering five keys. One YAMLIOTest reader alone has 20
refused openings for 91 selected key witnesses.

All six selected round-two readers report only `MemoryBuffer.h:28`
(byte 909). They account for 81 selected witnesses. For 37 additional
lookup-only keys, every missing-session reader has that exact sole
blocker, and any existing successful spelling at the same range
agrees. The round-two ledger records a mixed member invocation and
pins the mover `llvm::unwrap(LLVMOpaqueMemoryBuffer *)` at this root.
`DEFINE_SIMPLE_CONVERSION_FUNCTIONS` writes both `wrap` and `unwrap`
through one invocation. The block refusal clears in round three.
`World::retained_openings` currently withholds the whole query session
while a block is refused. The candidate release can defer lookup-only
pins while the opening's own refusal is adopted, then query the exact
projection after refolding. The 37 still need successful answers on
that new image. The native `memorybuffer-gate` reduction changes
`no_session` to a checked spelling at both lookup sites when the
unrelated block pin is supplied. The independently constructed post
image parses under Clang 19 and GCC.

Among the 75 keys with an exact-query refusal, 36 reach
`Landing(Stringized)`, 19 `NoEvidence`, seven `DependentName`, six
`HiddenEntity`, six `QualifierGlues`, two `QualifierUnstable`, and one
`UnsupportedForm`. A key can reach more than one answer.
`EXPECT_EQ(dyn_cast<MyDerivedType>(&B), nullptr)` in
`unittests/Support/ExtensibleRTTITest.cpp:79` shows the stringized class.
Kiln already exposes `respell_stringized_argument_admissible` and the
delivered literal location. Slip's Verify rule admits the literal change
when the edited argument accounts for it. Of the 36, 27 have lookup-only
provenance and no other observed query blocker. The other nine still
have independent provenance, a missing session, or another refusal.
The remaining exact-query answers supply no certificate for the tested
rooted spelling. `NoEvidence` alone does not identify a missing record.

The exact fold of the 68 lookup-only candidates reproduces the original
basis and mover roster, then projects 1,654 of 3,889 movers against
1,592. It gains 62 directly released keys and 15 downstream keys and
loses 15 prior movers. The net is 62 movers, or 1.6 percentage points.
This is a planning projection. The replay does not construct or verify
an edited image.

The 104-key projection adds all 36 stringized keys and gives 1,680 of
3,889 movers. It gains 87 directly released keys and 16 downstream
keys and loses 15 prior movers, a net gain of 88 or 2.3 percentage
points. This is an upper bound because nine stringized keys have
other evidence to resolve.

Adding the 37 candidates blocked only by the MemoryBuffer opening gives
1,727 of 3,889 movers. The fold gains 118 directly released keys and 32
downstream keys and loses the same 15 prior movers. The net gain is 135
movers, or 3.5 percentage points. The replay removes pins without writing
edits, so this figure is an upper bound for the implementation.

All 15 losses have an explicit stay witness. Ten follow S4 ADL rows
(one `h_ent`, two `h_op`, seven `h_reach`). The `adl_begin` witness
holds `llvm::Record` at `ADT/ADL.h@4136`. The record in turn holds
three primary-tied types and seven TableGen functions. The Google Test
raw-ostream lookup holds `line_iterator` and `SpecialCaseList`. The
iterator holds two physical comparison friends. These are fold
decisions on the changed pin set. The four Google Test-associated keys
also move in the measured slice control. Their slice verdict needs a
separate run because the SupportTests witnesses come from its own readers.
