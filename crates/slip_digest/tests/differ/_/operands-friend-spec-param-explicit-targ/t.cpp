#include "side.h"
// WP-260 (WP-241 re-check b N; T5 variant): a friend function template
// specialisation with an explicit template argument whose prototype parameter
// names `X` (`n::X` on side A, `::X` on side B; clang 19 accepts both). T5
// takes the friend-owned parameter's entries under the friend's `<operands>`.
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
template <class T> void ftn(T) {}
struct FE { friend void ftn<int (*)[sizeof(X)]>(int (*)[sizeof(X)]); };
}
