#include "side.h"
// WP-106 FR2 (SF2 / n31): NTTP type U<T> *.
template <class T> using U = __typeof_unqual__(T);
template <class T, U<T> *N> void g(T);
