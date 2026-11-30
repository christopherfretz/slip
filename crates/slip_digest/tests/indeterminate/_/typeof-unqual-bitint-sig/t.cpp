#include "side.h"
// WP-106 FR2 (WA1 / n05 / Kiln WP-3736): DependentBitInt width profile holds U<T> in signature.
template <class T> using U = __typeof_unqual__(T);
template <class T> void g(T, _BitInt(8 + __is_same(U<T>, int)));
