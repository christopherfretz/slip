#include "side.h"
// WP-106 item 5: null pointer of two types (int* against long*).
template <auto P> struct X {};
#ifdef B
X<static_cast<long *>(nullptr)> v;
#else
X<static_cast<int *>(nullptr)> v;
#endif
