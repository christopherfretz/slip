# KR24 — preserve hard diagnostics for rejected attribute subjects

**Sent as Kiln WP-4370.** The affected Slip pin is `d3d1d6964`.
Kiln WP-4307 covers subject checks for known, dropped attributes and
shares cases with this request.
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

The ignored `wp268_fr2_kr24_attribute_subject_matrix` test covers
54 namespace attributes and the separate function subject. The
standalone `objc_ownership(strong)`, `type_tag_for_datatype(mpi, int)`
and `opencl_unroll_hint(2)` namespace pins also track WP-4370. They
require `not_verified` with one `not_parsed` observer. The running
class `vecreturn` control uses the attribute on an accepted subject.
