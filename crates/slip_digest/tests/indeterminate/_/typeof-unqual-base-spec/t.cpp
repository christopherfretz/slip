#include "side.h"
// WP-106 FR2 (SF2 / n20): base-specifier Bx<U<T>>.
template <class T> using U = __typeof_unqual__(T);
template <class X> struct Bx {};
template <class T> struct S : Bx<U<T>> {};
