#include "side.h"
// WP-106 FR2 (SF2 / n12): NTTP default argument __is_const(U<T>).
template <class T> using U = __typeof_unqual__(T);
template <class T, int N = __is_const(U<T>)> int g(T) { return N; }
