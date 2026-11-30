#include "side.h"
// WP-106 item 1 (§4.2 rule 7): DependentDecltype keeps ParenExpr in profile mode.
#ifdef B
template <class T> struct S { T x; decltype((x)) f(); };
#else
template <class T> struct S { T x; decltype(x) f(); };
#endif
