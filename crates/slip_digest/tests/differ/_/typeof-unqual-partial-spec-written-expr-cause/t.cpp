#include "side.h"
// WP-106 fix round 3 (X13): K1 in the written arguments of a partial
// specialisation, hidden in a value (`v<UQ>` is `0` canonically): the
// scan of the arguments as written (`partial_spec_info`) gives the
// partial specialisation its cause, before MF2's refusal of its members.
using UQ = __typeof_unqual__(_Atomic int);
template <class X> constexpr int v = 0;
constexpr int k = v<_Atomic int>;
template <class T, int N> struct F {};
#ifdef B
template <class T> struct F<T, v<UQ>> { static constexpr int m = 1; };
long mark;
#else
template <class T> struct F<T, v<UQ>> { static constexpr int m = 1; };
int mark;
#endif
