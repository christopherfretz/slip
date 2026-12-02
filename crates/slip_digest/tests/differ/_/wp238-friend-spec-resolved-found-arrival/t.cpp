// std: c++20
#include "side.h"
// WP-238 (FD-1): resolved Specialization friend whose found set gains a losing candidate still differs.
namespace acme {
#ifdef B
template <class U> requires false constexpr int g(U u) { return 9; }
#endif
template <class U> constexpr int g(U u) { return u.p; }
struct C {
  friend constexpr int g<>(C);
private:
  int p = 1;
};
}
static_assert(acme::g(acme::C{}) == 1);
