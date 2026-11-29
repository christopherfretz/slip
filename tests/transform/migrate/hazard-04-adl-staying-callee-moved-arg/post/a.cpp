#include "dep/dep.h"
namespace acme {
struct Mine {
  int v;
};
}
constexpr int g() {
  acme::Mine m{8};
  return legacy::dep_fn(m);
}
static_assert(g() == 8);
