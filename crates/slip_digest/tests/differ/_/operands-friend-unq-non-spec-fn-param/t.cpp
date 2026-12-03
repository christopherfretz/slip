#include "side.h"
// WP-260 (WP-241 re-check b N; T5 negative control): an unqualified plain
// non-template function friend (`friend void pf(...)`). The friend declares
// `n::pf` (whose own parameter owns `sizeof(X)`), not a `Specialization`
// friend, so T5 must not fire on it.
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
struct FP { friend void pf(int (*)[sizeof(X)]); };
}
