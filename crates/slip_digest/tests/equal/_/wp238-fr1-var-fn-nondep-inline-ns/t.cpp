// std: c++20
#include "side.h"
// WP-238 FR1 variant: non-dependent Function friend through inline ns, `::acme::h(X)` vs `::acme::v1::h(X)`.
// clang++-19: both resolve to `acme::v1::h(acme::v1::X)` -> equal.
namespace acme { inline namespace v1 { struct X {}; int h(X); } }
namespace legacy {
struct C {
#ifdef B
  friend int ::acme::v1::h(acme::X);
#else
  friend int ::acme::h(acme::X);
#endif
};
}
