#include "side.h"
// §4.3 UnaryTransformKind `MakeSigned`: `__make_signed(T)` against `__make_unsigned(T)`.
#ifdef B
template <class T> struct S { __make_unsigned(T) m; };
#else
template <class T> struct S { __make_signed(T) m; };
#endif
