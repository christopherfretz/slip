# KR23 — diagnose and record the GNU error and warning attributes

**Sent.** Kiln WP-4308 reached Kiln main at `135ebde52` (batch 44).
WP-4307 is the follow-up for the subject checks of other known attributes.
Slip's pin `d3d1d6964` predates both.
[Kiln WP-4308](https://github.com/christopherfretz/kiln/pull/1184),
[Kiln WP-4307](https://github.com/christopherfretz/kiln/pull/1190)

On Clang 19, adding `__attribute__((error("boom")))` or
`__attribute__((warning("warn")))` to a namespace opening produces a
hard parse error. The GNU C++11 spelling does too. Slip's pinned Kiln
accepts and drops them. Under `relocate legacy => :: acme`, Slip
verifies these post-images against the corresponding plain namespace.
The namespace pins, including `m26` and the `error("x")` and
`warning("x")` rows from the subject matrix, track WP-4308.

`error("boom")` on a function declaration is different. This post-image
passes Clang 19's `-fsyntax-only` and fails `-c` when the call reaches
code generation. Its pre-image declares `legacy::a()` without the
attribute and calls it.

```cpp
namespace acme { __attribute__((error("boom"))) int a(); }
int u() { return acme::a(); }
```

WP-4308 adds the wrong-subject diagnostic and records both spellings
on function declarations with `AttrKind::ERROR`. The warning form
sets `ERROR_IS_WARNING`. The namespace pins require `not_verified`
with exactly one `not_parsed` observer. The Clang 19.1.7 replay of the
review probes ([`evidence/wp268-clang19-r2-probes.tsv`](evidence/wp268-clang19-r2-probes.tsv), regenerated in WP-268 FR4) also confirms that `x20` (GNU `error` on a
variable) and `x21` (GNU C++11 `warning` on a class) accept the pre-image
and reject the post-image. The FR3 replay at WP-4307 r1 (`1ff41c089`), which includes WP-4308,
recorded the corresponding function-only diagnostics.
[Reviewer diagnostics](https://github.com/christopherfretz/slip/blob/0a630a5e70bc7e4149d39e31071816db31729418/crates/slip_cli/tests/zz_review268r2/logs/probes-k4307r1.log)

| Function pin | Clang 19.1.7 | Slip expectation on the pin move |
|---|---|---|
| Called `error("boom")`, GNU and GNU C++11 (`x30`) | Both images pass `-fsyntax-only`. The call in the post-image fails `-c`. | `not_verified` once Kiln emits the `ERROR` node. The FR3 replay reports `indeterminate legacy::a()` while the kind is unclassified. The pin requires the single group `changed legacy::a()` after Slip classifies `ERROR`. |
| Uncalled `error("boom")` on both images (`c05`) | Both images pass syntax checking and object emission. | The running control verifies at the current pin and is expected to flip to `not_verified` when WP-4308 reaches Slip. The FR3 replay observed `indeterminate legacy::a()` on the unclassified `ERROR` node. |

The called C++11 (`x30`) and uncalled (`c05`) cases in that replay
both have syntax status 0 on each side; `x30` fails `-c` on the post-image only. The reviewer Clang log records
their code-generation outcomes. Both forms reported
`function unaccounted AttrNode/kind` at `1ff41c089`. The uncalled
case reported it on both images.
[Clang review log](https://github.com/christopherfretz/slip/blob/0a630a5e70bc7e4149d39e31071816db31729418/crates/slip_cli/tests/zz_review268r2/logs/clang-all.log)

The direct Kiln replay at batch 47 (`d7c6d9446`) found `ERROR` nodes
(kind 301) on both c05 declarations and on the x30 post-image. Both c05
objects compiled. For x30 the post-object command rejected the call
with `call to acme::a() marked "dontcall-error": boom`.

The three previously grouped `objc_ownership`, `type_tag_for_datatype`,
and `opencl_unroll_hint` subject pins track WP-4307 under
[KR24](KR24-attribute-subject-diagnostics.md).

## WP-268 FR4 neighbours

[`evidence/wp268-fr4-neighbours.tsv`](evidence/wp268-fr4-neighbours.tsv) records Clang 19.1.7, Kiln main `889e6a2a0` and Slip at `d3d1d6964`
for `error("boom")` and `warning("boom")` in every spelling, position,
entity and target of the FR4 hunt. Clang rejects the attribute on any
redeclaration, before or after the use, with `'error' attribute does not
appear on the first declaration` (48 shapes, including the pragma form
and `k08`); on a variable, record, enumerator or namespace with the
function-only diagnostic (192 shapes); and the call to an `error` function
in code generation (24 shapes, including the pragma form `p07`). Kiln main
gives the same text for all of them (scoped `'gnu::error'` in C++11
syntax). The pins are in `crates/slip_cli/tests/verify/wp268_neighbours.rs`. The pragma
forms on a non-function and the uncalled C++11 `c06` control already
behave at the pin (`not_verified`, and `verified` respectively).

## WP-285 template, macro and pragma-rule neighbours

[The regenerated WP-285 evidence](evidence/wp285-attr-shapes.tsv) adds
368 hard-diagnostic cases under Kiln WP-4308 and 192 error calls under
WP-4308 plus Slip's `ERROR` classification. The call cases pass
Clang syntax checking and fail object emission. Both Kiln
compatibility levels match that split.

The 96 explicit function-template-specialization cases belong to
**Kiln WP-4450**. They cover 48 `error` and 48 `warning` cases across
call and uncalled forms, four targets, and every effective spelling
in the cross. Clang requires the attribute on the first declaration.
Kiln emits a call-site error for the called `error` cases and
accepts the uncalled ones. Its `warning` cases compile. These pins
require the first-declaration diagnostic, including on the uncalled
specialization.

The same template replay found 320 index-validation cases. They
belong to **Kiln WP-4467**, documented in
[KR24](KR24-attribute-subject-diagnostics.md). They use type-tag
attributes.

Out-of-line class-template member definitions also exposed 36 Android
availability cases with the diagnosis missing from the instantiated
member. **Kiln WP-4468** owns that propagation gap.
