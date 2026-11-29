#include "dep/dep.h"
constexpr int x = 1;
namespace acme {
constexpr int mine = 20;
}
constexpr int f() {
  using namespace legacy;
  using namespace acme;
  return dep + mine;
}
constexpr int g() { return x; }
static_assert(f() == 30);
static_assert(g() == 1);
