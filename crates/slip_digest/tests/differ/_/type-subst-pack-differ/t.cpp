#include "side.h"
// WP-106 item 3: substituted pack elements <int, long> against <int, double> differ.
template <class... Ts> struct Box { static void f(Ts...); };
#ifdef B
decltype(&Box<int, double>::f) v;
#else
decltype(&Box<int, long>::f) v;
#endif
