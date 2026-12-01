#include "side.h"
// std: c++20
// WP-218 fix round 4, MF-1 (re-check d; ledger row 79): the pattern's
// dependent `new H2(t)` is not the first new-expression of the TU. A
// non-template `new int(1)`, a `new S` and a deduced `new H2(1)` come first
// in Kiln's arena, as in any TU that includes `<memory>`. Row 79's guard
// reads every `CXXNewExpr`, so the whole TU is refused
// (`kiln/new-ctad-undeduced`); a guard that read only the first one (mutant
// `md-first-new`) would not refuse it, and the call would be bound at the
// definition (`differ/_/wp218-fr3-new-ctad-wa`).
template <class T> struct H2 { T t; constexpr H2(T x) : t(x) {} };
struct S {};
int *pi = new int(1);
S *ps = new S;
H2<int> *ph = new H2(1);
long pick(const void *);
template <class T> auto f(T t) { return pick(new H2(t)); }
auto use = f(1);
