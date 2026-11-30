#include "side.h"
// §4.3 UnaryTransformKind `Decay`: `__decay(T)` against `__make_signed(T)`.
#ifdef B
template <class T> struct S { __make_signed(T) m; };
#else
template <class T> struct S { __decay(T) m; };
#endif
