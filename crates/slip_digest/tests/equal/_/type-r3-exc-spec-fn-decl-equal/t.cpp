#include "side.h"
// WP-106 item 1 (§4.2 rule 3): function declaration noexcept(true) equals noexcept.
#ifdef B
void f() noexcept;
#else
void f() noexcept(true);
#endif
