#include "side.h"
// WP-106 FR2 (SF3 / e04): class template specialisation W<T> cannot acquire top-level cv-qualifiers -> equal and determinate.
template <class T> struct W {};
#ifdef B
template <class T> struct S { __typeof_unqual__(W<T>) m; };
#else
template <class T> struct S { W<T> m; };
#endif
