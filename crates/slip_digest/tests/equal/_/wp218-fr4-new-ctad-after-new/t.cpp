#include "side.h"
// std: c++20
// WP-218 fix round 4, MF-1 (re-check d; former ledger row 81 refusal): the
// pattern's dependent `new H2(t)` is not the first new-expression of the TU
// (`new int(1)`, `new S`, `new H2(1)` come first). Fixed in WP-233 by Kiln
// WP-3880 (pin 7445c40de): `new H2(t)` is now type-dependent, so the TU is
// no longer refused and this pair is equal.
template <class T> struct H2 { T t; constexpr H2(T x) : t(x) {} };
struct S {};
int *pi = new int(1);
S *ps = new S;
H2<int> *ph = new H2(1);
long pick(const void *);
template <class T> auto f(T t) { return pick(new H2(t)); }
auto use = f(1);
