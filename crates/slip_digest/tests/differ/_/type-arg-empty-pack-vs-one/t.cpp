#include "side.h"
// WP-106 item 5: empty pack <> against one-element pack <int>.
template <class... Ts> struct X {};
#ifdef B
X<int> v;
#else
X<> v;
#endif
