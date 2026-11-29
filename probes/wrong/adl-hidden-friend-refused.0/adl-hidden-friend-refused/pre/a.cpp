#include "dep/dep.h"
namespace acme {
struct C {
  int v;
  friend constexpr int describe(C c) { return c.v; }
};
namespace sub {
constexpr int g() { return describe(C{4}); }
}
}
static_assert(acme::sub::g() == 4);
