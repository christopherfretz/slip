// std: c++20
#include "side.h"
// WP-238 (FD-1, kills M3b `operands::friend_form` qualifier scan mutant):
// `Q<sizeof(make(x))>::f()` (with and without leading `::`) must record the
// type component's expression template argument at site 4 (not drop it to site 9).
namespace lib { struct X {}; int make(X); }
lib::X x;
template <unsigned long N> struct Q { static int f(); };
struct F {
#ifdef B
  friend int ::Q<sizeof(lib::make(x))>::f();
#else
  friend int Q<sizeof(lib::make(x))>::f();
#endif
};
