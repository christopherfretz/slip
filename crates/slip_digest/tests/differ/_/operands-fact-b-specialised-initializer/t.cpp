#include "side.h"
// WP-156 fix round 3, KT1 2.9 fact (b): in `template <> int Q<4>::s =
// make(x);` Kiln held the initializer's names by the instantiated class
// `Q<4>`, not by the declaration, so the entry was also a site-9 entry of
// `Q<4>`'s operand unit. Since Kiln WP-4880 the declaration `Q<4>::s`
// holds them, as KT1 asked: `s`'s stream walks `make(x)` (its unit
// changes), and `Q<4>`'s operand unit no longer has the entry.
namespace lib { struct X {};
#ifndef B
int make(X);
#endif
}
template <class T> int make(T);
lib::X x;
template <int N> struct Q { static int s; };
template <int N> int Q<N>::s = 0;
template <> int Q<4>::s = make(x);
