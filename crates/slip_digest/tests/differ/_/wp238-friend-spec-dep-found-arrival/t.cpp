// std: c++20
#include "side.h"
// WP-238 (FD-1): dependent Specialization friend whose found set gains a losing candidate differs.
namespace acme {
#ifdef B
template <class U> requires false constexpr int g(U u) { return 9; }
#endif
template <class U> constexpr int g(U u) { return u.p; }
template <class T> struct S {
  friend constexpr int g<>(S);
private:
  int p = 1;
};
}
