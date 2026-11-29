#include "dep/dep.h"
namespace legacy {
struct C {
  int v;
  friend constexpr int describe(C c) { return c.v; }
};
namespace sub {
constexpr int g() { return describe(C{4}); }
}
}
static_assert(legacy::sub::g() == 4);
