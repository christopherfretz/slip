#include "side.h"
// §4.3 TypeOfOperand `Profile`: dependent typeof(expr) against plain T.
#ifdef B
template <class T> struct S { T x; T m; };
#else
template <class T> struct S { T x; __typeof__(x) m; };
#endif
