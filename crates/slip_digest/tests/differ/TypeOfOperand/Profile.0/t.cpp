#include "side.h"
// §4.3 TypeOfOperand `Profile.0`: two dependent typeof expression profiles.
#ifdef B
template <class T> struct S { T x; __typeof__(x + 1) m; };
#else
template <class T> struct S { T x; __typeof__(x) m; };
#endif
