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
| `stay-s3-policy-names-nothing` | §3.1 (`policy: <entry> names no entity`) | `M4-C1` |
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
| `shape-inline_ns` | §5.3 (`inline_mismatch`); §19 | `M4-M1b` |
| `shape-inline_ns2` | §15.1 MF4, MF12; §2 (closure); §6.2 R2, R3, R5 (c1) | `M4-R1b` |
| `shape-r3_components` | §15.1 MF9; §6.2 R3, R5 (c5), R10 | `M4-R1b` |
| `shape-r5_nested_merge` | §15.1 MF5; §6.2 R4, R5 (c1) | `M4-R1b` |
| `shape-r6a_adl_suppressed` | §15.1 MF6; §6.2 R6a (ii), R4 | `M4-R2` |
| `shape-r6b_builtin_enum` | §15.1 MF7; §6.2 R6b (ii) | `M4-R2` |
| `shape-rangefor_begin` | §15.1 (`stays()`); §4 S4; §5.1 M4; §6.2 R6c | `M4-R2` |
| `shape-udir_qualified` | §15.1 MF8; §7 U1 (`unpaired`); §6.2 R4 | `M4-R4` |
| `shape-udir_in_namespace` | §15.1 MF8; §7 U1 (`unpaired`); §6.2 R4 | `M4-R4` |

## Refusal anchors and pin entries

Rule (`09` §11.2): a refusal's `<file>:<line>:<col>` anchor is the 1-based line
and column of the first token of the construct its reason names (outermost
invocation for a macro expansion). Pin entries are qualified names — a function
with its parameter types (`legacy::f(int)`), any other entity bare — listed in
order of first declaration (`pin none` when empty).

| Reason | Anchor construct (first token) |
|---|---|
| `conditional_split` | the stayer member whose wrap crosses a conditional boundary |
| `include_split` | the `#include` directive |
| `inline_mismatch` | the inner namespace opening (`inline` or `namespace`) |
| `inline_reopening` | the inner namespace opening (`namespace`) |
| `linkage_block` | the `extern "C" {` linkage specification (`extern`) |
| `macro_body` | the macro expansion |
| `mixed_declaration` | the multi-declarator declaration |
| `mixed_expansion` | the macro invocation |
| `operator_captured` | the operator token |
