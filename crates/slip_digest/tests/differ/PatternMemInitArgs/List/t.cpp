#include "side.h"
// §9.5 PatternMemInitArgs `List`: a braced-init-list (A) vs parentheses (B); with `long` a `{x}` is a narrowing check the `(x)` lacks.
#ifdef B
template<class T> struct S { long a; S(T x) : a(x) {} };
#else
template<class T> struct S { long a; S(T x) : a{x} {} };
#endif
