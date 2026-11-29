#include "dep/dep.h"
namespace legacy {
struct C {
  int v;
  friend constexpr int describe(C c) { return c.v; }
};
} namespace acme {
constexpr int other() { return 5; }
}
static_assert(describe(legacy::C{4}) == 4);
static_assert(acme::other() == 5);
