#include "dep/dep.h"
namespace legacy {
constexpr int hash_value(const Dep *d) { return d->v; }
} namespace acme {
constexpr int other() { return 1; }
}
constexpr int call() {
  legacy::Dep d{42};
  return legacy::hash_value(&d);
}
static_assert(call() == 42);
static_assert(acme::other() == 1);
