#include "side.h"
// WP-106 item 1 (§4.2 rule 2): alias template naming different types differs.
template <class T> using Ptr = T *;
#ifdef B
Ptr<long> v;
#else
Ptr<int> v;
#endif
