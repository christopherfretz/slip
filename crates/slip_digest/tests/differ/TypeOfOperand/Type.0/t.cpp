#include "side.h"
// §4.3 TypeOfOperand `Type.0`: dependent __typeof_unqual__(T) against __typeof_unqual__(U) (Kiln WP-3736).
#ifdef B
template <class T, class U> struct S { __typeof_unqual__(U) m; };
#else
template <class T, class U> struct S { __typeof_unqual__(T) m; };
#endif
