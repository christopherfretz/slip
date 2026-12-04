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
| WP-4370 | The five namespace rows still verifying at `1ff41c089`, `external_source_symbol`, `objc_bridge_related`, `reinitializes`, `try_acquire_capability`, and `try_acquire_shared_capability` |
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
openings (`x02`, `x05`, `x06`, `x33`, `x34`). The argument-bearing
`try_acquire_capability` namespace probe (`x35`) belongs here too. The
WP-4307 r1 replay still verified all six. The pragma forms `x08`
and `x09` already produce the unsupported pragma diagnostic at the
current pin in the reviewer log. The accepted class `vecreturn` control
(`c04`) and function `cf_audited_transfer` control (`y12`) verify in
both reviewer runs. `y14` is a warning-only `swift_name` control in
Clang. [Current-pin reviewer probes](https://github.com/christopherfretz/slip/blob/0a630a5e70bc7e4149d39e31071816db31729418/crates/slip_cli/tests/zz_review268r2/logs/probes-head.log)

The fresh Clang archive (`fresh-clang-proof.tsv`) confirms pre-image
acceptance and post-image rejection for the wrong-subject probes above.
The target controls (`target-neighbours.tsv`) preserve that split on
`aarch64-linux-gnu` and `aarch64-linux-android31` for `x01` and `x34`.
For WP-4415, Clang accepts the pre-images and rejects the bare spellings
with `'availability' attribute takes one argument`. The same arity
diagnostic holds for the `x14b` namespace on `aarch64-linux-gnu` and
`x86_64-linux-android31`. Both reviewer Kiln replays still verified
the three bare cases. The malformed platform argument `x14d` tracks
the existing WP-4306 diagnostic under [KR22](KR22-namespace-availability.md).
[Clang review log](https://github.com/christopherfretz/slip/blob/0a630a5e70bc7e4149d39e31071816db31729418/crates/slip_cli/tests/zz_review268r2/logs/clang-all.log)
