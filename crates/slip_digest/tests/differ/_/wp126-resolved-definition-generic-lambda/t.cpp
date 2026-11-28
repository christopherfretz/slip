// std: c++20
#include "side.h"
// WP-126 item 2: a resolved `definition` unit holding a generic lambda writes its found set (`Fact::Found`) via `demand::write_part`.
int f(int);
#ifdef B
long f(long);
#endif
template<class T> int g(T) {
  auto l = [](auto u) -> decltype(f(u)) { return 0; };
  (void)l;
  return 0;
}
int u() { return g(1); }
