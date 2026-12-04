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

`error("boom")` on a function declaration is different. This post-image
passes Clang 19's `-fsyntax-only` and fails `-c` when the call reaches
code generation. Its pre-image declares `legacy::a()` without the
attribute and calls it.

```cpp
namespace acme { __attribute__((error("boom"))) int a(); }
int u() { return acme::a(); }
```

WP-4308 adds the wrong-subject diagnostic and a readable attribute on
function declarations. Slip's pins require `not_verified` with exactly
one `not_parsed` observer for the namespace cases. The called-function
case requires the single finding group `changed legacy::a()`.

The three previously grouped `objc_ownership`, `type_tag_for_datatype`,
and `opencl_unroll_hint` subject pins now track
[KR24](KR24-attribute-subject-diagnostics.md).
