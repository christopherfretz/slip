#include "dep/dep.h"
constexpr int x = 1;
namespace acme {
constexpr int mine = 20;
}
using namespace acme;
constexpr int f() {
  using namespace legacy;
  return dep + mine;
}
constexpr int g() { return x; }
static_assert(f() == 30);
static_assert(g() == 1);
