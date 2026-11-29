#include "dep/dep.h"
namespace acme {
struct C {
  int v;
  friend constexpr int describe(C c) { return c.v; }
};
constexpr int other() { return 5; }
}
static_assert(describe(acme::C{4}) == 4);
static_assert(acme::other() == 5);
