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
with exactly one `not_parsed` observer. The FR3 Clang proof archive
(`fresh-clang-proof.tsv`) also confirms that `x20` (GNU `error` on a
variable) and `x21` (GNU C++11 `warning` on a class) accept the pre-image
and reject the post-image. The FR3 replay at WP-4307 r1 (`1ff41c089`), which includes WP-4308,
recorded the corresponding function-only diagnostics.
[Reviewer diagnostics](https://github.com/christopherfretz/slip/blob/0a630a5e70bc7e4149d39e31071816db31729418/crates/slip_cli/tests/zz_review268r2/logs/probes-k4307r1.log)

| Function pin | Clang 19.1.7 | Slip expectation on the pin move |
|---|---|---|
| Called `error("boom")`, GNU and GNU C++11 (`x30`) | Both images pass `-fsyntax-only`. The call in the post-image fails `-c`. | `not_verified` once Kiln emits the `ERROR` node. The FR3 replay reports `indeterminate legacy::a()` while the kind is unclassified. The pin requires the single group `changed legacy::a()` after Slip classifies `ERROR`. |
| Uncalled `error("boom")` on both images (`c05`) | Both images pass syntax checking and object emission. | The running control verifies at the current pin and is expected to flip to `not_verified` when WP-4308 reaches Slip. The FR3 replay observed `indeterminate legacy::a()` on the unclassified `ERROR` node. |

The called C++11 and uncalled cases in the fresh Clang proof archive
both have syntax status 0 on each side. The reviewer Clang log records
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
