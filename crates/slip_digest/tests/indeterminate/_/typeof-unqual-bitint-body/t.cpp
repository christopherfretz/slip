#include "side.h"
// WP-106 FR2 (WA1 / n06 / Kiln WP-3736): DependentBitInt width profile holds U<T> in body.
template <class T> using U = __typeof_unqual__(T);
template <class T> int g(T) { using X = _BitInt(8 + __is_same(U<T>, int)); return (int)(X)256; }
