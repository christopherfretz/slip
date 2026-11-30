#include "side.h"
// WP-106 item 1 (§4.2 rule 7): decltype(x) is int, decltype((x)) is int&.
int x = 0;
#ifdef B
decltype((x)) v = x;
#else
decltype(x) v = x;
#endif
