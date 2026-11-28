#include "side.h"
// WP-106 item 1 (§4.2 rule 2): non-dependent void_t<int> equals void_t<long>.
template <class T> using void_t = void;
#ifdef B
void_t<long> *v;
#else
void_t<int> *v;
#endif
