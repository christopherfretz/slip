// std: c++26
#include "side.h"
// WP-106 item 2: pack indexing with dependent index I against I + 1.
#ifdef B
template <int I, class... Ts> struct S { Ts...[I + 1] m; };
#else
template <int I, class... Ts> struct S { Ts...[I] m; };
#endif
