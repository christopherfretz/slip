#include "side.h"
// WP-124 fix round F3: a local class in a lambda in a pattern; the cause lands on the unit that holds the lambda, a data member's default member initialiser; indeterminate under WP-124 (kiln/pattern-mem-initializers), it is determinate and changed since WP-214.
#ifdef B
#define X 2
#else
#define X 1
#endif
template<class T> struct S { int x = []{ struct L { int m; L() : m(X) {} }; return L().m; }(); };
