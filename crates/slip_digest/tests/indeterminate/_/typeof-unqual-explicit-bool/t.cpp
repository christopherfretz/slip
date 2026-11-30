#include "side.h"
// WP-106 FR2 (SF2 / n11): explicit(__is_const(U<T>)).
template <class T> using U = __typeof_unqual__(T);
struct S { template <class T> explicit(__is_const(U<T>)) S(T); };
