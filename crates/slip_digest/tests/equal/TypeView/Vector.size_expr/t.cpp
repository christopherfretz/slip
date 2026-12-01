#include "side.h"
// §4.3 TypeView `Vector.size_expr` (Kiln WP-3784): the `vector_size` argument
// as written is sugar; `count` is the fact.
#ifdef B
typedef int v4 __attribute__((vector_size(8 + 8)));
#else
typedef int v4 __attribute__((vector_size(16)));
#endif
v4 v;
