#include "side.h"
// WP-106 item 1 (§4.2 rule 2): nested alias templates naming int equal int.
template <class T> struct Box { template <class U> using A = U; template <class U> using K = U; using R = A<K<T>>; }; Box<int> keep;
#ifdef B
int v;
#else
Box<int>::R v;
#endif
