#include "side.h"
// WP-106 item 3: substituted default template argument equals replacement.
template <class T, class U = T> struct S { using R = U; }; S<int> keep;
#ifdef B
int v;
#else
S<int>::R v;
#endif
