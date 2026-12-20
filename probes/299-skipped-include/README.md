# Probe: `<order>` indeterminate, `unsupported kiln/skipped-include-rows`

A refusal seen while checking WP-299 with the real `gtest/gtest.h`: R1 on an
`<order>` key that is indeterminate in the **post-image** only, cause
`unsupported kiln/skipped-include-rows`. This directory reduces it.

Slip built from `main` (`8c2e2f36c`). `run.sh` runs `slip parse`, `declare`
and `verify` for one observer; `SLIP` names the binary.

## The smallest program (`minimal/`)

`minimal/inc/dep.h` (read-only: outside `--owned`):

```cpp
#if HAS_X
#include <typeinfo>
#endif
inline int dep() { return 1; }
```

`pre/a.cpp` defines `outer::legacy::use()` calling `dep()`; `post/a.cpp`
moves it to `acme::use()`; the rule is `relocate outer::legacy => :: acme`.

```sh
SLIP=path/to/slip ./run.sh minimal -I../inc -DHAS_X=0   # out-minimal-cmdline.txt
SLIP=path/to/slip ./run.sh minimal -I../inc             # out-minimal-plain.txt
```

* `-DHAS_X=0`: mismatch, one finding, `indeterminate <order>`, pre `-`, post
  `order unsupported kiln/skipped-include-rows`; `not_waived r1 unsupported
  kiln/skipped-include-rows`; note `cmdline skipped group at
  minimal/inc/dep.h:1:1 (HAS_X)`.
* no flag (the condition reads no configuration input): verified, nothing
  noted. This is the plain arm of WP-290's `dep.h` case.
* Control: the same `-DHAS_X=0` with `int dep_extra();` in place of the
  `#include` is verified (the group is counted in
  `verify.ownership.cmdline_skipped_groups`, not refused).

What raises it: Slip's limit (iii) (`spec/verify.md` §2.1;
`slip_digest/src/owned.rs`, `SKIPPED_GROUP_READS_CMDLINE_MACRO`): a skipped
conditional group in a read-only file whose condition read a command-line
`-D`/`-U` and that holds a skipped inclusion directive (`has_skipped_inc`)
makes `<order>` indeterminate. `unsupported` is Slip's cause class (a known
limit, waiting on Kiln per KR15), not a field of Kiln's record.

Why only the post-image: the cause is pending and is applied only in a walk
under a non-empty rule table where a rule matched (`walk.rs`,
`run_decided`). Step 1 digests the post-image under `Declared.rules`; step 4
digests the pre-image "with no rules" (`spec/verify.md` §3), so the pre side
never holds it. Kiln's record is the same in both images (same header, same
command line).

## The real case (`gtest/`)

`gtest/pre/a.cpp` includes `gtest/gtest.h` and streams a `std::string` into
`::testing::Message` from `lv::legacy::use`; the post moves it to `acme`.
Flags (LLVM's tree as `$LLVM`):

```
-std=c++17 -I$LLVM/llvm/include -I$LLVM/build/include
-I$LLVM/third-party/unittest/googletest/include
-I$LLVM/third-party/unittest/googlemock/include
-DGTEST_HAS_RTTI=0 -fno-rtti
```

The one read-only group that holds an inclusion and read the command-line
macro is `$LLVM/third-party/unittest/googletest/include/gtest/internal/gtest-port.h:576:1`:

```cpp
#if GTEST_HAS_RTTI
#include <typeinfo>
#endif
```

`out-gtest-cmdline.txt`: the `<order>` finding and the 11 noted command-line
groups (the others hold no inclusion). `out-gtest-no-D.txt`: the same
without `-DGTEST_HAS_RTTI=0` (gtest then decides RTTI from the predefine
`__GXX_RTTI`): no `<order>` finding, the groups are counted in
`verify.ownership.predefine_skipped_includes` instead. (The remaining
mismatch there is the separate R4 deduction findings, not this probe.)
