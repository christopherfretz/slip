// std: c++20
#include "side.h"
// WP-238 (FD-1): non-dependent template-id friend equal with vs without leading ::acme::.
namespace acme {
template <class U> constexpr int g(U u) { return u.p; }
struct C {
#ifdef B
  friend constexpr int ::acme::g<>(C);
#else
  friend constexpr int g<>(C);
#endif
private:
  int p = 1;
};
}
static_assert(acme::g(acme::C{}) == 1);
