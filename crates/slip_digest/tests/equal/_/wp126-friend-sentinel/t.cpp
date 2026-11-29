// std: c++20
#include "side.h"
// WP-126 item 1: ranges-view shape (`friend struct __sentinel;` vs `friend class __sentinel;`), equal and determinate.
template<class T> struct View {
  struct __sentinel;
  struct __iterator {
#ifdef B
    friend class __sentinel;
#else
    friend struct __sentinel;
#endif
  };
};
