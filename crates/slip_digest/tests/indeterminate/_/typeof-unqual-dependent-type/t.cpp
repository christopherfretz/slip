#include "side.h"
// WP-106 defect #3 guard: __typeof_unqual__(dependent type) drops unqual in Kiln canonicalisation -> indeterminate.
template <class T> struct S { __typeof_unqual__(T) m; };
