#include "side.h"
// WP-191 fix round 5 SF-e1: a subscript with a braced-init-list index
// (`llvm/Support/CFGUpdate.h:80`, `Operations[{From, To}] += ...`) is a
// type-dependent `CXXOperatorCallExpr` in the template, read as a
// dependent subscript and resolved under `f<int>` to the member
// `operator[]`; the unit is determinate (it was a debug-build panic).
// Side B spaces the same declarations differently.
template <class P, class Q> struct Pr { P a; Q b; };
template <class K, class V> struct M { V &operator[](const K &); };
#ifdef B
template <class T> void f(T a, T b) { M<Pr<T, T>, int>  m;  m[ { a, b } ] += 1; }
#else
template <class T> void f(T a, T b) { M<Pr<T, T>, int> m; m[{a, b}] += 1; }
#endif
void use() { f(1, 2); }
