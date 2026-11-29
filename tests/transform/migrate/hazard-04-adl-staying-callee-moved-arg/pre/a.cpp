#include "dep/dep.h"
namespace legacy {
struct Mine {
  int v;
};
}
constexpr int g() {
  legacy::Mine m{8};
  return dep_fn(m);
}
static_assert(g() == 8);
