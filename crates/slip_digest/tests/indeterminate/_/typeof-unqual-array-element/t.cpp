#include "side.h"
// WP-106 FR1 (Must-fix): __typeof_unqual__(T[4]) recurses into array element T -> indeterminate, while T* stays determinate.
template <class T> struct S { __typeof_unqual__(T[4]) u; __typeof_unqual__(T *) p; };
