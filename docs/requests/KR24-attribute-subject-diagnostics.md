# KR24 — preserve hard diagnostics for rejected attribute subjects

**Sent as Kiln WP-4370.** The affected Slip pin is `d3d1d6964`.
Kiln WP-4307 covers subject checks for known, dropped attributes.
WP-4415, under WP-4370, covers the separate bare `availability` arity
diagnostic.
[Kiln WP-4307](https://github.com/christopherfretz/kiln/pull/1190)

Clang 19 rejects the namespace subjects in the WP-268 review matrix
on `x86_64-unknown-linux-gnu`. The pinned Kiln accepts the same
post-images and their attributes do not affect the digest, so Slip
reports `verified` under `relocate legacy => :: acme`. The review
matrix and the selected argument forms are in `review-probes/268r1`
at `fca0f6dae`.

The same defect affects other subjects. Clang 19 rejects this function
declaration with `'vecreturn' attribute only applies to classes`.
The matching pre-image uses a plain `legacy::a()` definition.

```cpp
namespace acme { __attribute__((vecreturn)) int a() { return 1; } }
int u() { return acme::a(); }
```

## Pin assignments

The original ignored `wp268_fr2_kr24_attribute_subject_matrix` test
covered 54 namespace attribute rows and the separate `vecreturn`
function subject. Each wrong-subject pin requires `not_verified` with
one `not_parsed` observer and the applicable diagnostic. The FR3 replay
at WP-4307 r1 (`1ff41c089`), which includes WP-4308, reproduced 49
namespace rejections and the `vecreturn` function rejection. The other
five namespace rows still verified.
[Reviewer matrix results](https://github.com/christopherfretz/slip/blob/0a630a5e70bc7e4149d39e31071816db31729418/crates/slip_cli/tests/zz_review268r2/logs/k4307r1-wp268.log)

| Kiln work package | Pins |
|---|---|
| WP-4308 | `error("x")` and `warning("x")` on namespace openings, tracked with [KR23](KR23-error-warning-attributes.md) |
| WP-4307 | The 49 diagnosed namespace matrix rows (including the two WP-4308 rows), the `vecreturn` function row, and the standalone namespace pins `objc_ownership(strong)`, `type_tag_for_datatype(mpi, int)`, and `opencl_unroll_hint(2)` |
| WP-4370 | Three of the five namespace rows still verifying at `1ff41c089`: `external_source_symbol`, `objc_bridge_related`, and `reinitializes` |
| Design 257r limit 5 / WP-284 (compat level) | The other two, `try_acquire_capability` and `try_acquire_shared_capability`, and the argument-bearing namespace probe `x35`. Clang 19 rejects them; Clang 22 and Kiln at its default `-fclang-compat=22` accept them. Slip will run Kiln at the compile command compiler's level; Kiln main at `-fclang-compat=19` gives the Clang 19 text. |
| WP-4415 under WP-4370 | Bare `availability` on Linux and Android namespaces and on a function (`x14`, `x14b`, `x14c`) |

The WP-4307 subject probes also cover `objc_root_class` on a C++11
namespace, variable, statement, alias, and parameter (`x01`, `x03`,
`x23`, `x28`, `y06`), plus GNU namespace cases on Android and the default
target (`y07`, `y08`). They cover `vecreturn` on an enumerator and a scoped
function (`x04`, `y11`), `carries_dependency` on a typedef and variable
(`x07`, `y13`), and a bare `type_tag_for_datatype` on a namespace (`x27`).
The WP-4307 reviewer log records the expected hard diagnostic in each.
The independent FR3 replay reproduced every position and spelling pin.
[WP-4307 reviewer probes](https://github.com/christopherfretz/slip/blob/0a630a5e70bc7e4149d39e31071816db31729418/crates/slip_cli/tests/zz_review268r2/logs/probes-k4307r1.log)

WP-4370 also tracks the `reinitializes` subject and spelling probes on
a C++11 function and parameter, a GNU class, and GNU and C++11 namespace
openings (`x02`, `x05`, `x06`, `x33`, `x34`). The WP-4307 r1 replay still verified all five. The argument-bearing
`try_acquire_capability` namespace probe (`x35`) moved to the compat-level
label in WP-268 FR4, with the other compat-level subjects. The pragma forms `x08`
and `x09` already produce the unsupported pragma diagnostic at the
current pin in the reviewer log. The accepted class `vecreturn` control
(`c04`) and function `cf_audited_transfer` control (`y12`) verify in
both reviewer runs. `y14` is a warning-only `swift_name` control in
Clang. [Current-pin reviewer probes](https://github.com/christopherfretz/slip/blob/0a630a5e70bc7e4149d39e31071816db31729418/crates/slip_cli/tests/zz_review268r2/logs/probes-head.log)

The Clang 19.1.7 replay ([`evidence/wp268-clang19-r2-probes.tsv`](evidence/wp268-clang19-r2-probes.tsv), regenerated in WP-268 FR4) confirms pre-image
acceptance and post-image rejection for the wrong-subject probes above.
The target controls ([`evidence/wp268-clang19-target-neighbours.tsv`](evidence/wp268-clang19-target-neighbours.tsv)) preserve that split on
`aarch64-linux-gnu` and `aarch64-linux-android31` for `x01` and `x34`.
For WP-4415, Clang accepts the pre-images and rejects the bare spellings
with `'availability' attribute takes one argument`. The same arity
diagnostic holds for the `x14b` namespace on `aarch64-linux-gnu` and
`x86_64-linux-android31`. Both reviewer Kiln replays still verified
the three bare cases. The malformed platform argument `x14d` tracks
the existing WP-4306 diagnostic under [KR22](KR22-namespace-availability.md).
[Clang review log](https://github.com/christopherfretz/slip/blob/0a630a5e70bc7e4149d39e31071816db31729418/crates/slip_cli/tests/zz_review268r2/logs/clang-all.log)

## WP-268 FR4 neighbours

[`evidence/wp268-fr4-neighbours.tsv`](evidence/wp268-fr4-neighbours.tsv) records Clang 19.1.7, Kiln main `889e6a2a0` (at
`-fclang-compat=22` and `=19`) and Slip at `d3d1d6964` for bare
`availability`, `reinitializes`, `try_acquire_capability`,
`try_acquire_shared_capability`, `pointer_with_type_tag` and
`argument_with_type_tag` across spelling, position, entity and target.
Kiln main still accepts the 192 bare `availability` shapes (WP-4415) and
the 128 `reinitializes` shapes (WP-4370; its subject cells are
unmodelled). The 304 compat-level shapes are accepted at Kiln's default
level and rejected with Clang 19's exact text at `-fclang-compat=19`;
they are pinned under design 257r limit 5 / WP-284. The pins are in
`crates/slip_cli/tests/verify/wp268_neighbours.rs`.

## WP-285 template, macro and pragma-rule neighbours

[The regenerated evidence](evidence/wp285-attr-shapes.tsv) records
Clang 19.1.7, Kiln main `fdbce93ed` at both compatibility levels,
and Slip with pin `07530ba1e`. The new hard-diagnostic pins add
240 `reinitializes` cases under **Kiln WP-4370**, including static
and const member functions, and 472 bare `availability` cases
under **Kiln WP-4415**. A nonstatic non-const member is a control.
**Kiln WP-4307** owns the 224 type-tag subject cases Kiln now rejects
at both compatibility levels.

**Design 257r limit 5 / WP-284** covers 336 additional subject
cases that Kiln accepts at compatibility 22 and rejects at 19:
112 across the two type-tag families and 224 across the two
capability families. The compatibility-19 diagnostic is the pin.
The `error` and `warning` specialization cases are tracked in
[KR23](KR23-error-warning-attributes.md) under **Kiln WP-4450**.

**Kiln WP-4467** owns argument-index validation. For each of
`argument_with_type_tag` and `pointer_with_type_tag`, Clang rejects
160 new cases that Kiln accepts at both levels and Slip verifies.
Per family, 64 cases select implicit `this` in a class-template
member. The second index is out of bounds in 32 static
class-template-member cases, 32 function-template cases and 32
free-function cases. All 320 are ignored verification pins with
the exact Clang diagnostic.

For example, the pre-image below uses namespace `legacy` and omits
the attribute. Clang accepts the pre-image and diagnoses
`'argument_with_type_tag' attribute is invalid for the implicit this argument`
in the post-image.

```cpp
namespace acme {
template<class T> struct X {
  __attribute__((argument_with_type_tag(mpi,1,2))) int a(void*, int);
};
}
int u() { return acme::X<int>().a(nullptr, 0); }
```

**Kiln WP-4468** covers availability written on an out-of-line
class-template member definition. Clang rejects the use in 36
new cases and both Kiln levels accept it. The group has 12 each
for unavailable, strict introduced, and obsoleted on Android.
The dedicated ignored pin names WP-4468.
