# SupportTests namespace image lookup pins

The D-2a OFF run planned 1,408 of 3,889 owned units to move. At convergence, 344 final S6 pin keys had `spell_rejected:admit_image_lookup_failed` as their sole first-adoption reason. Another 13 keys had that reason alongside at least one other reason. The later Rule M control moved 1,592 units and had 339 sole-reason keys plus 19 mixed keys. Both runs used Kiln `6c57c29bc`.

| Run | Slip | Archive | Sole reason | Mixed reasons | Total |
| --- | --- | --- | ---: | ---: | ---: |
| D-2a OFF | `6ea71191d` | `probes/208a-support-off-store` | 344 | 13 | 357 |
| Rule M control | `51c5046f3` | `probes/206c-support-store` | 339 | 19 | 358 |

The control contains all 1,827 OFF key and site rows, including their round and availability status. Five `llvm::ms_demangle` keys acquire a second `macro_split_kiln_refused` reason. `llvm::ms_demangle::BackrefContext` adds one mixed key across three new ranges. The matching rows let a typed control observation inform the corresponding historical OFF site analysis. The typed observations retain their control-run provenance.

## Where the refusal comes from

`spell_rejected:admit_image_lookup_failed` is the string attached by `admit_moved` in `crates/slip_refactor/src/relocate/requalify/spell.rs`. It resolves the proposed namespace path with Kiln's `resolve_ns_path` after introducing the destination namespace and rehoming the first child on the path. The query has yet to look up the terminal declaration. The string identifies the failing namespace projection and loses the typed `NsViewError`.

On a `NotPlainText` error on another opening of the projected child, Slip allows the site to attempt the D-1 ladder. It treats `Unanswerable` the same way. Other structural reasons continue to refuse. D-1 requires a binding key and an independently editable file-tier site, then a common usable spelling from every reader of the file. The first-adoption reason is recorded after judge deferral.

K-2 adds synthetic using declarations to positional lookup. The capsule records a failing namespace projection, whereas K-2 addresses whether named declarations become visible at their proposed points of use. Attribution to K-2 requires a reproducer where the projected using declaration preserves the binding.

## Key reconciliation

The archive stores the exact aggregate first-adoption reason counts in `summary.json`. `pins-explain.N` records the effective per-key site counts and coarse reason sets. The round's EDTS records each refusal range, the keys pinned by that range, and the raw per-site spelling subcode. The raw rows include sites deferred by D-1. Both runs evaluated the pin-adopting rounds before any judge preview and without directive fallback growth. Each round also records its nondeferred spelling counts in the judge pre-pin list.

Constrain each raw refusal to be active or deferred. A macro or an ineligible refusal is active. Retain exactly the effective site count and all coarse classes for each pin key. Match the effective totals per coarse class and spelling subcode. Then retain keys still recorded as explicit S6 pin roots in the final stay ledger, using their first-adopting round. The upper bound after this step contains exactly as many lookup-class keys as the summary on both runs. This determines membership even where the individual site is still ambiguous.

Five lookup-class keys could also have an `anchor_unnamed` pin after local propagation. The global mixed-class count requires two of the five. Of the ten candidate pairs, only the two `llvm::dyn_cast_if_present` keys (`1a814c93f…`, `659c9a65b…`) satisfy the retained evidence on both runs. The three sole-reason keys are `llvm::support::detail::RepeatAdapter`, `llvm::support::detail::PadAdapter`, and `llvm::support::endian::Writer`.

The potential active ranges put 276 control keys exclusively in file text, 79 exclusively in macro text, and 3 in both. The corresponding OFF counts are 275, 79, and 3. The archives retain a macro marker on the refusal. Exact tier, looked-up name role, and binding routes require the typed replay.

## Guarded reopening with an existing split proof

The reduction in `evidence/218-pin-census/repros/guarded-reopening` puts a guarded, read-only reopening of `legacy::detail` in a header and moves a different opening. The whole-child counterfactual returns `NotPlainText` on the read-only opening. The actual split retains that opening. The call `detail::f` and the type `S` have the same failure in file text and in macro argument text. D-1 post-certifies the file-text pair. The macro-argument pair emits zero offers and pins both keys.

Kiln `RequalSession::with_retained_openings` models this exact split. `respell_admissible_projected` certifies the rooted `::acme::detail` prefix at each site, including the macro argument landings. Clang 19 and GCC accept the before and after sources. The reduction isolates a Slip certificate-consumption gap. Its corpus reach requires replaying the actual planned opening segments, directives and landings per reader.

## Position-dependent builtin with an existing in-place proof

The reduction in `evidence/218-pin-census/repros/position-builtin` has a plain read-only reopening and a token-pasted `marker_8` at a fixed line in the owned file. The old query has an unpositioned generated namespace opening. Kiln correctly returns `PositionBuiltin` because an insertion could change the paste. Slip records this as a structural refusal and offers no D-1 rung. The file-tier call and type both become pins.

The planned declaration move renames the already-entered opening in place. `RequalSession::with_retained_openings` and `respell_admissible_projected` certify both references while the paste stays on its original line. The native Map replay confirms the same typed answers from Slip's current split-session builder and matches the stored inputs, edits, and pins. This is a second fixture for the certificate-consumption gap, at file tier.

## Five-observer scout

The local scout used `Casting.cpp`, `CommandLineTest.cpp`, `EndianStreamTest.cpp`, `FormatVariadicTest.cpp`, and `Path.cpp` on the same Kiln pin. This selected run changes fold closure. It supplies examples and a check of the existing proof interface. The SupportTests control remains the census population.

The round-4 basis contained 168 explicit S6 pin keys first adopted with the lookup reason in rounds 1–3. All 15 selected observer-round replays matched their original Map input, edit, and pin records. The 168 keys partition into 135 `PositionBuiltin`, 29 `NotPlainText`, and 4 with both kinds across witnesses.

For 24 keys, every recorded refusing reader at every adopting lookup site returned a rooted spelling from the existing exact split session. Those are candidate releases subject to ordinary reader agreement, lexical and macro-fate guards, and Verify. For 64 keys every involved refusal had no available exact split session in that round. Other keys had a mixture of answers, a typed refusal, or an unrecorded projection answer. The lookup-class census alone does not estimate movers.
