#include "side.h"
// WP-106 item 2: P<int> against P<long> on a template template parameter.
#ifdef B
template <template <class> class P> struct S { P<long> m; };
#else
template <template <class> class P> struct S { P<int> m; };
#endif
