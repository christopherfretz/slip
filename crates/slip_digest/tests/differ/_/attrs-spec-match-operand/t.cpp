#include "side.h"
// §10.1 rule: the operand of an attribute the explicit specialisation has from the primary template is its own (WP-616).
namespace N { struct E {}; template <class T> char f(const T &, ...); }
namespace N {
#ifdef B
int f(const N::E &, int);
#endif
}
template <class T> __attribute__((aligned(sizeof(f(T{}, 0)) == 1 ? 16 : 64))) int h(T) { return 0; }
template <> int h<N::E>(N::E) { return 1; }
