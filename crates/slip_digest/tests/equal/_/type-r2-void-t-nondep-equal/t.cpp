#include "side.h"
// WP-106 item 1 (§4.2 rule 2): non-dependent void_t<int> equals void_t<long>.
template <class T> struct Box { template <class U> using void_t = void; using R = void_t<T>; }; Box<int> k1; Box<long> k2;
#ifdef B
Box<long>::R *v;
#else
Box<int>::R *v;
#endif
