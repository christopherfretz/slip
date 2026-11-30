#include "side.h"
// WP-106 FR1 (Must-fix): __typeof_unqual__(T*) cannot acquire top-level cv-qualifiers -> equal and determinate.
#ifdef B
template <class T> struct S { T *m; };
#else
template <class T> struct S { __typeof_unqual__(T *) m; };
#endif
