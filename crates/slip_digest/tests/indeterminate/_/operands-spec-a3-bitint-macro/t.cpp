#include "side.h"
// WP-156 fix round 4 (ruling 1, A3): `make` is dependent in the pattern and binds to `lib::make` in the specialisation on side A and to `::make<lib::X>` on side B, in a place no stream walks; the specialisation's own row (Kiln §18.9) is a site-9 entry of its unit.
namespace lib { struct X {};
#ifndef B
int make(X);
#endif
}
template <class T> int make(T);
lib::X x;
template <class T> struct Wr { T m; };
template <int N> struct W2 { int f() { return N; } };
#define CAST(w, v) ((_BitInt(w))(v))
template <class T> int c37(T t) { return (int)CAST(sizeof(make(t)) * 8, 1); }
int u37 = c37(x);
