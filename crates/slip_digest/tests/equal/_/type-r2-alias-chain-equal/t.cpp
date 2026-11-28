#include "side.h"
// WP-106 item 1 (§4.2 rule 2): nested alias templates naming int equal int.
template <class T> using A = T; template <class T> using K = T;
#ifdef B
int v;
#else
A<K<int>> v;
#endif
