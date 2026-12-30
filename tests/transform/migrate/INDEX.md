# Migration fixture index

Cases for `docs/design/09-namespace-migration.md`, ordered by section.

| Case | 09 rule | Package that un-xfails it |
|---|---|---|
| `stay-s1-specialisation-of-dependency-template` | §4 S1; §5.1 M4; §6.2 R4 | `M4-C1` |
| `stay-s1-forward-declared-dependency-class-other-observer` | §4 S1; §3.3 (two-observer fold); §5.1 M4 | `M4-C1` |
| `stay-s1-declared-by-dependency-macro` | §4 S1; §5.3 (whole macro invocation); §5.1 M3 | `M4-C1` |
| `stay-s1-owned-definition-of-dependency-function` | §4 S1; §5.1 M4 | `M4-C1` |
| `stay-s2-declared-never-defined` | §4 S2; §5.1 M4; §6.2 R4 | `M4-C1` |
| `stay-s2-policy-moves` | §4 S2; §3.1 (`moves`); §5.1 M1 | `M4-C1` |
| `stay-s3-policy-entry` | §4 S3; §3.1 (`stay`); §5.1 M3; §6.2 R4 | `M4-C1` |
| `stay-s3-policy-names-nothing` | §3.1 (`slip: policy: <entry> names no entity`, input error status 3) | `M4-C1` |
| `migrate-policy-unknown-entry` | §3.1, §4 S5, §20 (`slip: policy: <line>: unknown entry`, input error status 3; ruling 4) | `M4-C1` |
| `only-nested-namespace-moves` | §3.1 (`only <namespace>::*`); §4 S3 (`outside_only`) | `WP-396` |
| `only-one-entity-moves` | §3.1 (`only <entity>`); §4 S3 (`outside_only`) | `WP-396` |
| `only-and-stay-on-one-unit` | §3.1 (`stay` wins over `only`); §4 S3 | `WP-396` |
| `only-unit-kept-by-s7` | §3.1 (`only`); §4 S3, S7 | `WP-396` |
| `only-names-nothing` | §3.1 (`slip: policy: only <target> names no entity`, input error status 3) | `WP-396` |
| `only-wildcard-reaches-unnamed-and-inline` | §3.1 (`only <namespace>::*` reach); §8 (unnamed and inline namespaces inside) | `WP-396` |
| `only-wildcard-inline-segment-written` | §3.1 (wildcard path writes inline segments); §8 | `WP-396` |
| `only-wildcard-inline-segment-elided-names-nothing` | §3.1 (an elided inline segment names nothing, input error status 3) | `WP-396` |
| `only-tu-local-units-stay` | §4 S3 (`outside_only` over TU-local units); §8 | `WP-396` |
| `survey-only-stayers-reported` | §11.1 section 2 (`policy bindings:` and `notes:` for `only` stayers) | `WP-396` |
| `stay-s7-specialisation-of-pinned-template` | §4 S7; §5.1 M4; §6.2 R4 | `M4-C1` |
| `stay-member-stays-with-unit` | §2 (unit of movement); §4; §5.1 M4, M5 | `M4-C1` |
| `stay-nested-namespace-view` | §2 (view); §4; §5.1 M3 | `M4-C1` |
| `move-block-renamed` | §5.1 M1 | `M4-M1a` |
| `move-nested-form` | §5.1 M1; §8 | `M4-M1a` |
| `move-all-stayers-untouched` | §5.1 M2 | `M4-M1a` |
| `move-all-stayers-with-skipped-group-before` | §5.1 M4 (byte-defined); §5.2 (mixed, skipped group uncovered) | `M4-M1b` |
| `move-all-stayers-with-skipped-group-after` | §5.1 M4 (byte-defined); §5.2 (mixed, skipped group uncovered) | `M4-M1b` |
| `move-out-of-line-qualifier` | §5.1 M5; §6.2 R3 | `M4-M1a` |
| `move-unnamed-inside` | §5.1 M1; §8 (unnamed namespaces inside) | `M4-M1a` |
| `move-extern-c-inside` | §5.1 M1; §8 (`extern "C"` inside the root) | `M4-M1a` |
| `move-two-observers-agree` | §5.2 (why observers agree); §5.1 M3 | `M4-M1b` |
| `move-braces-from-macro-refused` | §5.1 M1; §5.3 (`macro_body`); §9.3 | `M4-M1a` |
| `move-inline-mismatch-root-forward-refused` | §5.3 (`inline_mismatch`, root form: inline root, non-inline destination in a read-only dependency) | `M4-M1a` |
| `move-inline-mismatch-root-reverse-refused` | §5.3 (`inline_mismatch`, root form: non-inline root, inline destination in a read-only dependency) | `M4-M1a` |
| `move-stayer-middle` | §5.1 M3; §5.4 (indentation) | `M4-M1b` |
| `move-stayer-first-no-empty-block` | §5.1 M4 | `M4-M1b` |
| `move-stayer-last` | §5.1 M4 | `M4-M1b` |
| `move-run-of-two` | §5.1 M3 (maximal run) | `M4-M1b` |
| `move-run-broken-by-if` | §5.1 M3 (directive ends run) | `M4-M1b` |
| `move-run-broken-by-include` | §5.1 M3; §5.3 (`#include` ends run) | `M4-M1b` |
| `move-nested-chain-wrap` | §5.1 M3 (one brace per opening) | `M4-M1b` |
| `move-nested-form-one-brace` | §5.1 M3 (`namespace legacy::a::b {` is one brace); §8 | `M4-M1b` |
| `move-deep-first-full-wrap` | §5.1 M4 (applies only to root opening) | `M4-M1b` |
| `move-attribute-repeated` | §5.1 (header copied with attributes) | `M4-M1b` |
| `move-inline-repeated` | §5.1 (header copied with `inline`); §8 | `M4-M1b` |
| `move-inline-reopening-refused` | §5.3 (`inline_reopening`) | `M4-M1b` |
| `move-inline-mismatch-refused` | §5.3 (`inline_mismatch`) | `M4-M1b` |
| `move-member-with-ifndef-ok` | §5.3 (member containing directives) | `M4-M1b` |
| `move-macro-invocation-member` | §5.3 (whole macro invocation member); §9.3 | `M4-M1b` |
| `move-mixed-expansion-refused` | §5.3 (`mixed_expansion`) | `M4-M1b` |
| `move-mixed-declaration-refused` | §5.3 (`mixed_declaration`) | `M4-M1b` |
| `move-readonly-include-wrapped` | §5.3 (`#include` of read-only file at member level) | `M4-M1b` |
| `move-include-split-refused` | §5.3 (`include_split`) | `M4-M1b` |
| `move-conditional-split-refused` | §5.3 (`conditional_split`) | `M4-M1b` |
| `move-linkage-block-refused` | §5.3 (`linkage_block`) | `M4-M1b` |
| `shape-r2a_qualifier_first` | §15.1 MF4; §6.2 R2, R3, R5 (c1) | `M4-R1b` |
| `shape-inline_ns` | §5.3 (`inline_mismatch`) | `M4-M1b` |
| `shape-inline_ns2` | §15.1 MF4, MF12; §2 (closure); §6.2 R2, R3, R5 (c1) | `M4-R1b` |
| `shape-r3_components` | §15.1 MF9; §6.2 R3, R5 (c5), R10 | `M4-R1b` |
| `shape-r5_nested_merge` | §15.1 MF5; §6.2 R4, R5 (c1) | `M4-R1b` |
| `shape-r6a_adl_suppressed` | §15.1 MF6; §6.2 R6a (ii), R4 | `M4-R2` |
| `shape-r6b_builtin_enum` | §15.1 MF7; §6.2 R6b (ii) | `M4-R2` |
| `shape-rangefor_begin` | §15.1 (`stays()`); §4 S4; §5.1 M4; §6.2 R6c | `M4-R2` |
| `shape-udir_qualified` | §15.1 MF8; §7 U1 (`unpaired`); §6.2 R4 | `M4-R4` |
| `shape-udir_in_namespace` | §15.1 MF8; §7 U1 (`unpaired`); §6.2 R4 | `M4-R4` |
| `requalify-r1-readonly-user-refused` | §6.2 R1 (`not_owned`) | `M4-R1a` |
| `requalify-r1-readonly-template-adl-split-refused` | §6.2 R1 (`not_owned`); §11.3; §20 (ruling 1) | `M4-R2` |
| `requalify-r2-local-scope-kept` | §6.2 R2(0); §19 MF1 (review 1 `s11`, both halves) | `M4-R1a` |
| `requalify-r2a-kept` | §6.2 R2(a) | `M4-R1a` |
| `requalify-r2b-both-move` | §6.2 R2(b) | `M4-R1a` |
| `requalify-r2c-directive` | §6.2 R2(c) | `M4-R1a` |
| `requalify-r3-two-views` | §6.2 R3, R2(a) | `M4-R1a` |
| `requalify-r3-leading-colons-kept` | §6.2 R3 (leading `::`) | `M4-R1a` |
| `requalify-r4-target-stays` | §6.2 R4 (full path from root) | `M4-R1a` |
| `requalify-r4-context-stays` | §6.2 R4; §4 S3 | `M4-R1a` |
| `requalify-r4-template-id-cxx17` | §6.2 R4; §6.3 (C++17 template-id) | `M4-R1a` |
| `requalify-r4-unnamed-namespace-omitted` | §6.2 R4 (unnamed namespace omitted) | `M4-R1a` |
| `requalify-r4-inline-namespace-omitted` | §6.2 R4 (inline namespace omitted) | `M4-R1a` |
| `requalify-r5-captured` | §6.2 R5 (c1), R4 | `M4-R1b` |
| `requalify-r5-captured-in-other-observer-of-file` | §6.2 R5; §3.3 item 3 | `M4-R1b` |
| `requalify-r5-not-captured-by-unrelated-observer` | §6.2 R5; §1.2 X4 | `M4-R1b` |
| `requalify-r5-namespace-merge-exempt` | §6.2 R5 (`merge-only` exemption) | `M4-R1b` |
| `requalify-r5-inline-namespace` | §6.2 R5 (c1); §2 (closure) | `M4-R1b` |
| `requalify-r5-directive-in-destination` | §6.2 R5 (c1); §2 (closure) | `M4-R1b` |
| `requalify-r7-designator` | §6.2 R7, R2(0), R2(d) (designators) | `M4-R1a` |
| `requalify-r10-root-shadowed` | §6.2 R10, R5 (c1)/(c5) | `M4-R1b` |
| `requalify-r11-arrival-owned` | §6.2 R11, R5 (c3), R4 | `M4-R1b` |
| `requalify-r11-arrival-readonly-refused` | §6.2 R11 (`not_owned`) | `M4-R1b` |
| `requalify-r12-crossing` | §6.2 R12 (`crossing`) | `M4-R1a` |
| `requalify-r12-macro-no-edit` | §6.2 R12 (crossing expansion needing no edit is silent) | `M4-R1a` |
| `requalify-r12-crossing-readonly-refused` | §6.2 R12, R1 (`not_owned` in read-only file) | `M4-R1a` |
| `requalify-keep-vote-two-configurations` | §3.4 (`keep` vote); §11.3 (`contested`); §6.2 R2(0), R4; `edits.md` §5.4 | `M4-R1a` |
| `move-define-name-qualifier-contested` | §3.4 (`keep` vote); §9.3; §6.2 R3 (`contested`, WP-193 W5) | `M4-R1a` |
| `two-view` | §2 (two views); §5.1 M1; §6.2 R2–R4; §17.4 pipeline | `M4-R1a` |
| `dependency-keeps-old-root` | §2; §5.1 M1; §6.2 R2–R4; §17.4 pipeline | `M4-R1a` |
| `new-root-already-used` | §2 (resident); §4 S5; §5.1 M4; §6.2 R5, R11; §17.4 pipeline | `M4-M1b`, `M4-R1b` |
| `adl-home-is-associated-kept` | §6.2 R6a (i) | `M4-R2` |
| `adl-callee-moves-arg-stays-qualified` | §6.2 R6a (i), R4; §4 S4 | `M4-R2` |
| `adl-hidden-friend-refused` | §6.2 R6a (ii) (`adl_only`); §11.3; §20 (ruling 2) | `M4-R2` |
| `adl-hidden-friend-greedy-kept` | §6.2 R6a (iii) (review 1 `s02`) | `M4-R2` |
| `adl-both-kept-by-context` | §6.2 R6a (i), R2(b); §4 S4 | `M4-R2` |
| `adl-suppressed-by-object` | §6.2 R6a (ii), R4 (review 2 `r6a_adl_suppressed`) | `M4-R2` |
| `adl-greedy-in-home-refused` | §6.2 R6a (iii) (`adl_captured`); §6.4 (review 1 `s01`) | `M4-R2` |
| `adl-greedy-elsewhere-qualified` | §6.2 R6a (iii), R4 | `M4-R2` |
| `operator-member-kept` | §6.2 R6b | `M4-R2` |
| `operator-s4-stays-kept` | §4 S4; §6.2 R6b (i); §5.1 M4 | `M4-R2` |
| `operator-split-refused` | §4 S4; §6.2 R6b (i) (`operator_split`) | `M4-R2` |
| `operator-hidden-by-nearer-namespace-refused` | §6.2 R6b (i) (`operator_split`); §11.3 (review 1 `s12` (b)) | `M4-R2` |
| `operator-builtin-greedy-refused` | §6.2 R6b (ii) (`operator_captured`) (review 2 `r6b_builtin_enum`) | `M4-R2` |
| `operator-arrival-nontemplate-kept-and-verified` | §6.2 R6b (iii) | `M4-R2` |
| `operator-rewritten-comparison` | §6.2 R6b (i); §16 KM1 | `M4-R2` |
| `operator-unknown-operand-refused` | §6.2 R6b (`operator_unknown`, U2 interim, `pin none`); §11.3; §20 (ruling 3) | `M4-R2` |
| `operator-r6b-u6-unknown-refused` | §6.2 R6b (`operator_unknown`, U6 depth > 64, `pin none`); §11.3 | `M4-R2` |
| `operator-r6b-unknown-ordinary-refused` | §6.2 R6b (`operator_unknown`, U2 + `Unqualified` failing (i) alone); §11.3 | `M4-R2` |
| `operator-dependent-uninstantiated-not-refused` | §6.2 R6b; §12.3 G-pat (`verified_with_residue`, `pattern_unwitnessed`); §20 (ruling 3) | `M4-R2`, `M4-V2a` |
| `operator-dependent-uninstantiated-verified` | §6.2 R6b; §20 (ruling 3: without destination operator, `verified`) | `M4-R2` |
| `operator-udir-unknown-refused` | §6.2 R6b (`operator_unknown`, Kiln WP-3722 interim, `pin none`); §16; §20 (ruling 3) | `M4-R2` |
| `udl-through-directive` | §6.2 R6b; §7 U1; §8 (`operator""_x`) | `M4-R2`, `M4-R4` |
| `range-for-adl-begin-split-refused` | §6.2 R6c (`implicit_split`) | `M4-R2` |
| `range-for-member-kept` | §6.2 R6c | `M4-R2` |
| `rangefor_begin` | §4 S4; §6.2 R6c; §5.1 M4 (review 2 `rangefor_begin`) | `M4-R2` |
| `binding-get-split-refused` | §6.2 R6c (`implicit_split`) | `M4-R2` |
| `binding-get-kept` | §4 S4 (a); §6.2 R6c (`get` kept with staying operand) | `M4-R2` |
| `implicit-conversion-kept` | §6.2 R6c | `M4-R2` |
| `operator-r6c-conversion-kept` | §6.2 R6c (cross-side member conversion kept) | `M4-R2` |
| `operator-r6c-new-delete` | §6.2 R6c (class member `operator new`/`delete`) | `M4-R2` |
| `operator-r6c-coroutine` | §4 S4; §6.2 R6c (coroutine `promise_type` and `operator co_await`) | `M4-R2` |
| `operator-r6c-defaulted-comparison` | §4 S4; §6.2 R6c (defaulted `operator==`) | `M4-R2` |
| `s4-assoc-namespace-not-side` | §4 S4; §6.2 R6b (i); §5.1 M4 (review 1 `s10`) | `M4-R2` |
| `s4-pointer-parameter` | §4 S4 (pointer parameter) | `M4-R2` |
| `s4-template-argument` | §4 S4 (template argument) | `M4-R2` |
| `s4-dependency-template` | §4 S4 (dependency template) | `M4-R2` |
| `s4-no-root-parameter-moves` | §4 S4 (no root-namespace parameter) | `M4-R2` |
| `s4-use-holds-callee` | §4 S4 (b); §5.1 M4; §20 (ruling 1) | `M4-R2` |
| `s4-use-holds-function-template` | §4 S4 (b); §5.1 M4; §20 (ruling 1) | `M4-R2` |
| `readonly-template-adl-split-refused` | §4 S4 (b); §6.2 R1 (`not_owned`); §11.3; §20 (ruling 1) | `M4-R2` |
| `dependent-found-set-stays-qualified` | §6.2 R9; §12.3 G-dep | `M4-R6` |
| `dependent-found-set-stays-interim-refused` | §6.2 R9 (`dependent`, interim) | `M4-R1a` |
| `dependent-split-refused` | §6.2 R9 (`dependent_split`) | `M4-R6` |
| `dependent-split-interim-refused` | §6.2 R9 (`dependent`, interim) | `M4-R1a` |
| `dependent-split-context-moves-refused` | §6.2 R9 (`dependent_split`); §11.3; §20 (ruling 6) | `M4-R6` |
| `dependent-split-context-moves-interim-refused` | §6.2 R9 (`dependent`, interim); §11.3; §20 (ruling 6) | `M4-R1a` |
| `dependent-adl-at-instantiation-refused` | §6.2 R9 (`dependent_adl`) | `M4-R6` |
| `dependent-adl-at-instantiation-interim-refused` | §6.2 R9 (`dependent`, interim) | `M4-R1a` |
| `dependent-uninstantiated-witness` | §6.2 R9; §12.3 G-dep (`verified_with_residue`) | `M4-R6` |
| `dependent-uninstantiated-witness-interim-refused` | §6.2 R9 (`dependent`, interim) | `M4-R1a` |
| `dependent-no-edit-empty-set-kept` | §6.2 R9 (review 1 `s08`; no edit needed, so no interim refusal) | `M4-R6` |
| `dependent-operator-pattern-accepted` | §6.2 R6b (iii), R9; §12.3 G-pat (review 1 `s12` (a); no edit needed) | `M4-R6`, `M4-V2a` |
| `directive-none-moves-untouched` | §7 U1 | `M4-R4` |
| `directive-paired` | §7 U1; §5.4 (rank 2) | `M4-R4` |
| `directive-retargeted` | §7 U1 | `M4-R4` |
| `directive-destination-undeclared-qualifies` | §7 U1 (i) (`unpaired`); §6.2 R4 | `M4-R4` |
| `directive-captured-in-own-file-respelled` | §7 U1 (ii); §6.2 R5 (c4), R4 | `M4-R4` |
| `directive-captured-declaring-name-ignored` | §7 U1 (ii) | `M4-R4` |
| `directive-block-scope-reach` | §7 U1 (ii) (block scope) | `M4-R4` |
| `using-decl-respelled` | §7 U2; §6.2 R3 | `M4-R4` |
| `using-decl-split` | §7 U2 | `M4-R4` |
| `using-decl-captured-refused` | §7 U2 (`using_captured`, review 1 `s03`) | `M4-R4` |
| `using-decl-class-scope` | §7 U2; §6.2 R3 | `M4-R4` |
| `using-decl-u2-other-side` | §7 U2; §6.2 R4 (name found through other side's using-declaration) | `M4-R4` |
| `using-decl-u2-same-side-kept` | §7 U2; §5.1 M6 (name found through same-side using-declaration kept) | `M4-R4` |
| `alias-retargeted` | §7 U3 | `M4-R4` |
| `alias-kept` | §7 U3 | `M4-R4` |
| `alias-u3-none-reached-stayer-view` | §7 U3 (none reached, with a stayer's view) | `M4-R4` |
| `alias-mixed-uses-respelled` | §7 U3; §6.2 R3 (covers `requalify-r3-alias-component`) | `M4-R4` |
| `alias-in-moved-block-respelled-from-root` | §7 U3; §5.1 M6; §6.2 R3/R4 (review 1 `s04`) | `M4-R4` |
| `friend-qualified` | §7 U4; §6.2 R3 | `M4-R4` |
| `friend-unqualified-redeclares` | §7 U4 | `M4-R4` |
| `friend-first-declaration-refused` | §7 U4 (`friend_first_declaration`) | `M4-R4` |
| `friend-hidden-moves-with-class` | §7 U4; §4 S4 | `M4-R4` |
| `s5-function-other-overload-not-collision` | §4 S5 (functions by key) | `M4-R1b` |
| `s5-same-signature-pinned` | §4 S5; §5.1 M4 | `M4-R1b` |
| `s5-class-by-name` | §4 S5; §5.1 M4 | `M4-R1b` |
| `s5-function-template-same-key-pinned` | §4 S5; §5.1 M4; §20 (ruling 4) | `M4-R1b` |
| `s5-function-template-other-constraint-not-collision` | §4 S5; §20 (ruling 4) | `M4-R1b` |
| `s5-function-against-object-pinned` | §4 S5; §5.1 M4; §20 (ruling 4) | `M4-R1b` |
| `s5-hidden-friend-against-object-pins-class` | §4 S5; §5.1 M4; §20 (ruling 4) | `M4-R1b` |
| `shape-s01-vector-targ-arrival` | §6.2 R6a (iii) (`adl_captured`); §6.4 (review 1 `s01`) | `M4-R2` |
| `shape-s02-hidden-friend-capture` | §6.2 R6a (iii); §19 MF5 (review 1 `s02`) | `M4-R2` |
| `shape-s03-using-split` | §7 U2 (`using_captured`); §19 (review 1 `s03`) | `M4-R4` |
| `shape-s04-alias-in-moved-block` | §7 U3; §6.2 R3/R4; §19 (review 1 `s04`) | `M4-R4` |
| `shape-s05-externc-udl` | §8; §5.1 M3; §7 U1; §6.2 R6b (review 1 `s05`) | `M4-R4` |
| `shape-s06-partial-spec` | §4 S1; §5.1 M3; §6.2 R4 (review 1 `s06`) | `M4-R1a` |
| `shape-s07-default-arg` | §6.2 R4, R6a; §5.1 M4 (review 1 `s07`) | `M4-R2` |
| `shape-s08-concept-requires` | §6.2 R9 (review 1 `s08`) | `M4-R6` |
| `shape-s09-macro-both` | §6.2 R12 (`crossing`); §9.2 item 5; §9.3; §20 (review 1 `s09`; ruling 5) | `M4-R5` |
| `shape-s10-s4-assoc-ns` | §4 S4; §6.2 R6b (i); §19 (review 1 `s10`) | `M4-R2` |
| `shape-s11-scope-exempt` | §6.2 R2(0); §19 MF1 (review 1 `s11`) | `M4-R1a` |
| `shape-s12-dep-operator-pattern` | §6.2 R6b (i) (`operator_split`); §19 MF3 (review 1 `s12` (b)) | `M4-R2` |
| `shape-s13-begin-ns-wrap` | §9.3; §19 MF6 (review 1 `s13`) | `M4-R5` |
| `hazard-01-unqualified-dep-in-moved` | 03 §7 #1; 09 §6.2 R4 | `M4-R1a` |
| `hazard-02-qualified-moved-entity` | 03 §7 #2; 09 §6.2 R3 | `M4-R1a` |
| `hazard-03-adl-moved-callee-staying-arg` | 03 §7 #3; 09 §6.2 R6a (i), R4; §4 S4 | `M4-R2` |
| `hazard-04-adl-staying-callee-moved-arg` | 03 §7 #4; 09 §6.2 R6a (i), R4 | `M4-R2` |
| `hazard-05-adl-operator-split` | 03 §7 #5; 09 §6.2 R6b (i) (`operator_split`) | `M4-R2` |
| `hazard-06-dep-template-customisation-point` | 03 §7 #6; 09 §4 S4; §6.2 R1 | `M4-R2` |
| `hazard-06-dep-template-customisation-point-uninstantiated` | 03 §7 #6; 09 §4 S4 (a) (isolated without ADL use) | `M4-R2` |
| `hazard-07-dep-template-specialisation` | 03 §7 #7; 09 §4 S1; §5.1 M3; §6.2 R4 | `M4-M1b`, `M4-R1a` |
| `hazard-08-directives-aliases-usings` | 03 §7 #8; 09 §7 U1–U3 | `M4-R4` |
| `hazard-09-destination-collision-and-capture` | 03 §7 #9; 09 §4 S5; §6.2 R5 (c1), R4 | `M4-R1b` |
| `hazard-10-friend-and-elaborated-spec` | 03 §7 #10; 09 §6.2 R7; §7 U4 | `M4-R4` |
| `hazard-11-inline-anon-extern-c` | 03 §7 #11; 09 §8; §5.1 M1, M3 | `M4-M1b` |
| `hazard-12-owned-macro-body` | 03 §7 #12; 09 §9.2 | `M4-R5` |
| `hazard-13-readonly-macro-body-refused` | 03 §7 #13; 09 §9.1 (tier 2r); §6.2 R1, R8 (`macro_body`) | `M4-R5` |
| `hazard-14-string-literal-untouched` | 03 §7 #14; 09 §8 (strings untouched) | `M4-C1` |
| *(03 §7 #15 — non-applicable)* | 03 §7 #15 (comments, documentation, build files, other languages): out of scope of semantic namespace migration (`09 §8`: never edited); no case. | — |
| `hazard-16-inactive-if-uncovered` | 03 §7 #16; 09 §9.4; `edits.md` §8.4 (`verified_with_residue`, `not_compiled` at `legacy`/`mine` tokens) | `M4-R5` |
| `macro-pasted-refused` | §9.1 (`pasted`, tier 3 / `PasteOperand`); §6.2 R4, R8 | `M4-R5` |
| `planted-operator-eq` | §1.3 O5; §6.2 R6b (iii) | `M4-R2` |
| `planted-greedy-operator-template` | §1.3 O5; §6.2 R6b (ii) (`operator_captured`) | `M4-R2` |
| `planted-swap-template` | §1.3 O5; §6.2 R6a (iii) (`adl_captured`) | `M4-R2` |
| `planted-to-string-template` | §1.3 O5; §6.2 R6a (iii) (`adl_captured`) | `M4-R2` |
| `planted-hash-value-template` | §1.3 O5; §6.2 R6a (iii) (`adl_captured`) | `M4-R2` |
| `planted-cpo` | §1.3 O5; §6.2 R6a (ii), R4 | `M4-R2` |
| `survey-closure` | §11.1 section 1 (closure: read-only mover users & owned files entered only via read-only) | `M4-S0` (active) |
| `survey-stay-set` | §11.1 section 2 (stay set counts & lists: S1, S2, S3, S7; S4/S5 pending) | `M4-S0` (active) |
| `survey-declared-never-defined` | §11.1 section 3 (S2 across two observers; unimplemented classes) | `M4-S0` (active) |
| `survey-collisions` | §11.1 section 4 (collisions: `pending M4-R1b`) | `M4-S0` (active) |
| `survey-macro-audit` | §11.1 section 5 (owned, crossing, and read-only macros) | `M4-S0` (active) |
| `survey-unlisted` | §11.1 section 6 (files in neither list that declare under the root) | `M4-S0` (active) |
| `survey-uncovered` | §11.1 section 7 (two-observer intersection & per-directory totals) | `M4-S0` (active) |
| `survey-strings-rtti-symbols` | §11.1 section 8 (string literals, `typeid().name()`, `__PRETTY_FUNCTION__`, `dlsym`) | `M4-S0` (active) |
| `survey-operator-bridges` | §11.1 section 9 (moving enum + staying dependency operator bridge) | `M4-S0` (active) |
| `survey-adl-watch-list` | §11.1 section 10 (ADL watch list: `pending WP-196`) | `M4-S0` (active) |
| `survey-census` | §11.1 section 11 (WP-166 census summary) | `M4-S0` (active) |
| `survey-estimate` | §11.1 section 12 (per-directory and total movers/stayers/edits/refusals) | `M4-S0` (active) |
| `survey-policy-entry-names-nothing` | §3.1 (`slip: policy: <entry> names no entity`, exit status 3) | `M4-S0` (active) |
| `survey-policy-unknown-entry` | §3.1 (`slip: policy: <line>: unknown entry`, exit status 3) | `M4-S0` (active) |
| `survey-closure-readonly-user` | §11.1 section 1 (read-only user of mover reported) | `M4-S0` (active) |
| `survey-uncovered-affected-identifiers` | §9.4, §11.1 section 7 (raw-token affected moving identifiers) | `M4-S0` (active) |
| `survey-file-no-observer-reads` | §11.1 section 7 (owned file on disk read by no observer) | `M4-S0` (active) |
| `survey-typeid-name-listed` | §11.1 section 8 (`typeid(...).name()` listed) | `M4-S0` (active) |
| `survey-bitmask-enum-bridge-printed` | §11.1 section 9 (bitmask enum `operator|` suggested bridge) | `M4-S0` (active) |
| `survey-directive-table-one-pass` | §3.3, §7 U1 (multi-directive TU; `m4.s0.directive_table_passes == 1`) | `M4-S0` (active) |
| `survey-name-binds-two-units` | `migrate.md` §4.2, §10 (name target binding two overloads prints `policy bindings:` and `notes:`) | `M4-S0` (active) |
| `nested-survey-readers` | §11.1 sections 5 to 8 under `--from outer::legacy --to outer::acme` (WP-394: the survey reads the renamed component, and the root where a path is spelled from it) | `M4-S0` (active) |

## Refusal anchors and pin entries

Rule (`09` §11.2): a refusal's `<file>:<line>:<col>` anchor uses `<file>`
relative to the source root with `/` separators, and the 1-based line and column
of the first token of the construct its reason names (outermost invocation for a
macro expansion). Pin entries are qualified names — a function with its
parameter types (`legacy::f(int)`), any other entity (a function template
included) bare — listed in order of first declaration (`pin none` when empty).

| Reason | Anchor construct (first token) |
|---|---|
| `adl_captured` | the unqualified callee name |
| `adl_only` | the unqualified callee name |
| `conditional_split` | the stayer member whose wrap crosses a conditional boundary |
| `contested` | the reference whose configurations vote `replace` and `keep` |
| `crossing` | the macro expansion |
| `dependent` | the dependent unqualified name |
| `dependent_adl` | the dependent unqualified name |
| `dependent_split` | the dependent unqualified name |
| `friend_first_declaration` | the `friend` declaration (`friend`) |
| `implicit_split` | the implicit-lookup construct (`for` or `auto`) |
| `include_split` | the `#include` directive |
| `inline_mismatch` | the inner namespace opening (`inline` or `namespace`) |
| `inline_reopening` | the inner namespace opening (`namespace`) |
| `linkage_block` | the `extern "C" {` linkage specification (`extern`) |
| `macro_body` | the macro expansion |
| `mixed_declaration` | the multi-declarator declaration |
| `mixed_expansion` | the macro invocation |
| `not_owned` | the reference, call, or macro invocation in the read-only file |
| `operator_captured` | the operator token |
| `operator_split` | the operator token |
| `operator_unknown` | the operator token |
| `pasted` | the outermost macro invocation |
| `using_captured` | the `using` declaration (`using`) |

## Omitted

- **03 §7 #15** (comments, documentation, build files, other languages): out of
  scope of semantic namespace migration (`09` §8: never edited).
- **09 §6.2 R6b unknown-type rows U1, U3, U4, U5, U7** (defensive fail-closed
  guards in `M4-R3a`'s type walk, not constructible as `clang-lint`-clean C++20
  migration fixtures; U2 and U6 are covered by `operator-unknown-operand-refused`,
  `operator-r6b-unknown-ordinary-refused`, and `operator-r6b-u6-unknown-refused`):
  - **U1** (error type) and **U3** (bound member function / builtin function
    operand): ill-formed C++, rejected by `--clang-lint`.
  - **U4** (undeduced `auto` / CTAD placeholder outside a dependent expression):
    unreachable as a canonical operand type of a non-dependent expression in
    error-free C++20 (deduced placeholders canonicalise to their deduced type;
    dependent placeholders make the operator expression type-dependent); covered
    at unit-test level in `M4-R3a` (WP-176).
  - **U5** (`std::meta::info` reflection/splice): C++26 only, not C++20 /
    `clang++-19`.
  - **U7** (future Kiln kind / AST defect): unreachable at this Kiln pin.
- **09 §9.2–§9.4 / §10** (full macro tier-2, uncovered-range, and generated-code
  fixtures beyond WP-178's scope): belong to `M4-H1c`.

## Dropped

- `s5-allow-overload` (09 §3.1, §4 S5, §20 — WP-178 ruling 4): `allow-overload`
  was withdrawn; an unknown policy entry is now an input error
  (`migrate-policy-unknown-entry`).
- `requalify-r3-alias-component` (WP-178 Fix Round 1, N-2): byte-identical to
  `alias-mixed-uses-respelled`; dropped down to `alias-mixed-uses-respelled`
  (`M4-R4`, since deciding the mixed alias requires U3 in `M4-R4`).
