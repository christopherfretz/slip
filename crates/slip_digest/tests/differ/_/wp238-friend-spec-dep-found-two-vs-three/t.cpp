// std: c++20
#include "side.h"
// WP-238 (FD-1, kills M1a `found` mutant): both sides have >= 2 candidates so
// `entity` is `None` on both sides; side B adds a 3rd candidate so only `found` differs.
namespace acme {
template <class U> constexpr int g(U u) { return u.p; }
template <class U> constexpr int g(U u, int) { return u.p; }
#ifdef B
template <class U> requires false constexpr int g(U u) { return 9; }
#endif
template <class T> struct S {
  friend constexpr int g<>(S);
private:
  int p = 1;
};
}
