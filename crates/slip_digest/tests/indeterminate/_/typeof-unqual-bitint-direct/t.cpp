#include "side.h"
// WP-106 FR2 (WA1 / n07 / Kiln WP-3736): DependentBitInt width profile holds __typeof_unqual__(T) directly.
template <class T> void g(T, _BitInt(8 + __is_same(__typeof_unqual__(T), int)));
