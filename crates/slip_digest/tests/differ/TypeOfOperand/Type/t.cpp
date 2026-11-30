#include "side.h"
// §4.3 TypeOfOperand `Type`: dependent __typeof_unqual__(T) against plain T (Kiln WP-3736).
#ifdef B
template <class T> struct S { T m; };
#else
template <class T> struct S { __typeof_unqual__(T) m; };
#endif
