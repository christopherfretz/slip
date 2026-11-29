#include "side.h"
// WP-156 fix round 4 (ruling 3): `make(x)` in the body of a lambda called in an array bound binds to `lib::make` on side A and to `::make<lib::X>` on side B; it is a name that binds outside the expression, written at site 9; the same in a requires-expression whose parameter is the argument (`rq`).
namespace lib { struct X {};
#ifndef B
int make(X);
#endif
}
template <class T> int make(T);
lib::X x;
template <class T> struct Wr { T m; };
template <int N> struct W2 { int f() { return N; } };
int la[([] { return sizeof(make(x)); }())];
int lf() { char b[([] { struct L { int m; }; return sizeof(L) + sizeof(make(x)); }())]; return sizeof(b); }
char rq[requires(lib::X t) { make(t); } ? 4 : 4];
