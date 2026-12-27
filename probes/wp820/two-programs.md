# Two programs from the review of the run ledger's first cut (WP-820)

Both show a word of the report (`judged_control.holds[].keys[].why`) that two
sentences of the spec described too widely. The code stays as it is; the
sentences are corrected and each program becomes a permanent test.

## 1. A unit near an error and a finding can read `diagnostic`

Run with the helper of `crates/slip_cli/tests/migrate_run/wp820_holds.rs`:
`run("again", "c++20", main, extra, &[], 17)`.

dep/a.h

    #pragma once
    namespace legacy { constexpr int only() { return 4; } constexpr int only1() { return 1; } }
    #define SIZE() only()
    #define SIZE1() only1()

dep/b.h

    #pragma once
    namespace legacy { constexpr int only1() { return 1; } struct B { char c[4]; }; }
    namespace acme { struct B { char c[5]; }; }
    #define SIZE() sizeof(B)
    #define SIZE1() only1()

f.h

    #pragma once
    namespace legacy { inline int first() { return SIZE1(); } namespace { struct T { char c[SIZE()]; }; } int unrelated(); }

m.cpp

    #include "dep/a.h"
    #include "f.h"
    int b();
    namespace legacy { int unrelated() { return 7; } }
    int main() { return sizeof(legacy::T) + legacy::first() + legacy::unrelated() + b(); }

b.cpp

    #include "dep/b.h"
    #include "f.h"
    int b() { return sizeof(legacy::T) + legacy::first(); }

Seen: the hold of plan 3 has the key `T` with `why` `diagnostic`; its origin is
a finding (`Changed`) of b.cpp and an error of m.cpp.

## 2. A site with an error and a finding reads either reason

Two units, `-std=c++20 -I<src>`, `slip migrate run -j 1 --from legacy --to acme
--judged-control --closed-world`, `dep/` read-only, run in 8 directories.

dep/a.h

    #pragma once
    namespace acme { inline int h(unsigned) { return 1; } }

dep/b.h

    #pragma once
    namespace acme { inline int h(int) { return 2; } }

f.h

    #pragma once
    namespace legacy { inline int h(long) { return 4; } }
    #define TWO(x, y, v) inline int x() { return v; } inline int y() { return 0; }
    namespace legacy { TWO(e, k, legacy::h(0)) }

m.cpp

    #include "dep/a.h"
    #include "f.h"
    int b();
    int main() { return legacy::e() + legacy::k() + b(); }

b.cpp

    #include "dep/b.h"
    #include "f.h"
    int b() { return legacy::e(); }

Seen: the hold of plan 2 has `legacy::k()` with `why` `diagnostic` in 5 of the
8 directories (b.cpp, which has the finding, is read first) and `finding` in 3
(m.cpp first). `legacy::e()` is `finding` in all.
