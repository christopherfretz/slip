#include "dep/dep.h"
namespace legacy {
constexpr int hash_value(const other::Box<Dep> &b) { return b.val.v; }
} namespace acme {
constexpr int other_fn() { return 1; }
}
constexpr int call() {
  other::Box<legacy::Dep> b{{13}};
  return legacy::hash_value(b);
}
static_assert(call() == 13);
static_assert(acme::other_fn() == 1);
