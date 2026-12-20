#include "side.h"
// WP-260 (WP-241 re-check b SF; digest-kinds §10.4): a friend specialisation
// whose prototype parameter holds a lambda in `sizeof`, whose body names `X`
// (`n::X` on side A, `::X` on side B; clang 19 accepts both). The parameter is
// linked to no function, so the closure has no stream that numbers it: the
// friend's operand unit is indeterminate (`Unsupported("local/closure-owner")`)
// and fails closed. Since WP-475 its cause reaches the friend key and
// the befriending class, including that class's operand unit (T5).
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
template <class T> void ftn(T) {}
struct FL { friend void ftn<>(int (*)[sizeof([] { return X{}; }())]); };
}
