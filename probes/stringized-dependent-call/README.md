# Probe: a stringized argument holding a dependent call is not accepted in the template pattern

Seen on the LLVM `support` target, `unittests/Support/HashBuilderTest.cpp:274`:

```cpp
TYPED_TEST(HashBuilderTest, HashStdString) {
  using HE = TypeParam;
  EXPECT_EQ(hashWithBuilder<HE>(std::string("123")),
            hashWithBuilder<HE>(llvm::StringRef("123")));
}
```

Respelling `llvm::StringRef` as `mason::StringRef` is refuted by the judge with a
`changed StringLiteral` finding at the `EXPECT_EQ` (gtest stringizes the argument),
so the site's ladder ends in a hard pin of `llvm::StringRef`. That pin keeps the
class in `llvm` while its free operators move, and it harmed 140 readers in one
judged pass.

## The smallest program (`dependent/`)

```cpp
// a.h
namespace llvm {
struct S { const char *p; S(const char *q) : p(q) {} };
} // namespace llvm

// a.cpp
#include "a.h"
int rep(const char *, int x) { return x; }
#define ONE(x) rep(#x, x)
template <class HE> int hw(llvm::S s) { return s.p[0]; }
template <class T> struct P {
  int run() { return ONE(hw<T>(llvm::S("123"))); }
};
int use() { return P<int>().run(); }
```

`SLIP=path/to/slip ./run.sh dependent`: the migration's own verify round
rejects the unit, which is frozen (`pin_none`, moved 0/1). The verify shard
holds one finding: `changed`, `P::run()`, `a.cpp:6:22`, node `StringLiteral`.
Its `relaxed` section accepts the same literal for `P<int>::run()::<definition>`
(the instantiation), but nothing covers the template pattern `P::run()`.

## The control (`control/`)

The same program with `hw<int>` in place of `hw<T>` (the call is no longer
dependent): migrated, verified, with
`note: stringised argument changed ... P::run() (1)` and the same note for
`P<int>::run()::<definition>`.

## What it shows

- The trigger is a dependent call inside the stringized argument in a
  template's pattern. gtest is not needed.
- Forwarding is not the cause. An argument passed through a second macro
  (`#define TWO(x) ONE(x)`) before `#` is applied verifies. So does the real
  `EXPECT_EQ` with a non-dependent call, including inside a `TYPED_TEST`.

Built at the Slip head `995cf2fd8051` with the Kiln pin `107764d22685`.
