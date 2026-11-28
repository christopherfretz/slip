#include "side.h"
// WP-106 FR1 (R02): dependent __typeof__(T) with unqual == false is equal and determinate.
#ifdef B
template <class T> struct S { T m; };
#else
template <class T> struct S { __typeof__(T) m; };
#endif
