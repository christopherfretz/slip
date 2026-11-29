// std: c++20
#include "side.h"
// WP-126 FR1 (kills R12): resolved friend specialisation whose written template argument holds an own spelling (`Fact::Chosen`).
using size_t = decltype(sizeof(0));
struct Obj {
  void* operator new(size_t, long);
#ifdef B
  void* operator new(size_t, int);
#endif
};
template<size_t N> void h();
struct C {
  friend void h<sizeof(new (1) Obj)>();
};
