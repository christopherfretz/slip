#include "side.h"
// WP-106 fix round 3 (X13), a differ pair until fix round 4: K1 in the
// written arguments of a partial specialisation, hidden in a value
// (`v<UQ>` is `0` canonically). Fix round 4 (MF) refuses every unit of a
// unit holding K1 sugar (`walk::refuse_k1_tu`).
using UQ = __typeof_unqual__(_Atomic int);
template <class X> constexpr int v = 0;
constexpr int k = v<_Atomic int>;
template <class T, int N> struct F {};
template <class T> struct F<T, v<UQ>> { static constexpr int m = 1; };
int mark;
