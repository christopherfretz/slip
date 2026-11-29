#include "side.h"
// WP-207 (M3): the virtual-overrides list is sorted by key. In the template
// pattern `D`, base `T` is dependent so neither `a` nor `b` is virtual there
// (both go into sorted `members-other`); in `D<Base>::<definition>`, both
// override `Base`'s virtual functions (no new vtable slot) and appear only in
// the virtual-overrides list. Declaring them in opposite order stays equal
// when sorted, and fails if the list is unsorted.
struct Base {
  virtual int a() const { return 1; }
  virtual int b() const { return 2; }
};
template <class T> struct D : T {
#ifndef B
  int a() const { return 10; }
  int b() const { return 20; }
#else
  int b() const { return 20; }
  int a() const { return 10; }
#endif
};
D<Base> d{};
