#include "side.h"
// WP-106 item 3: class template member instantiated twice (int against long) differs.
template <class T> struct S { using R = T; };
#ifdef B
S<long>::R v;
#else
S<int>::R v;
#endif
