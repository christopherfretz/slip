#include "dep/dep.h"
namespace acme {
constexpr int hash_value(const legacy::Dep *d) { return d->v; }
constexpr int other() { return 1; }
}
constexpr int call() {
  legacy::Dep d{42};
  return legacy::hash_value(&d);
}
static_assert(call() == 42);
static_assert(acme::other() == 1);
