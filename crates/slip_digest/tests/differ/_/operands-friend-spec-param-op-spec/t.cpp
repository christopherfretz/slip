#include "side.h"
// WP-260 (WP-241 re-check b N; T5 variant): a friend `operator==<>` template
// specialisation whose prototype parameter names `X` (`n::X` on side A, `::X`
// on side B; clang 19 accepts both). T5 takes the friend-owned parameter's
// entries under the friend's `<operands>`.
struct X { int b; };
namespace n {
#ifndef B
struct X { int a; };
#endif
struct FO;
template <class T> bool operator==(T, const FO &) { return true; }
struct FO { friend bool operator==<>(int (*)[sizeof(X)], const FO &); };
}
