// std: c++20
#include "side.h"
// digest-kinds §2.4 (WP-602): the block's using-declaration names another enumerator of a dependent enumeration, and nothing uses it.
template<class T> int g() {
#ifdef B
  using T::e2;
#else
  using T::e1;
#endif
  return 0;
}
