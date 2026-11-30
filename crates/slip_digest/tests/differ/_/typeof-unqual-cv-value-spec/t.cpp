#include "side.h"
// WP-106 fix round 3 (MF2): a `__typeof_unqual__(T)` that only meets
// cv-qualifiers is read as clang reads it once instantiated (`U<const int>`
// is `int`), and with no `_Atomic` or address space in the unit the
// specialisations are not refused: side B defines `X<true>`, side A
// `X<false>`.
template <class T> using U = __typeof_unqual__(T);
template <bool> struct X { int a; };
#ifdef B
template <> struct X<__is_same(U<const int>, int)> { int b; };
#else
template <> struct X<false> { int b; };
#endif
