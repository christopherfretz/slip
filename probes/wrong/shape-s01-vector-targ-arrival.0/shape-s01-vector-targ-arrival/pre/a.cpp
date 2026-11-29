#include "dep/dep.h"
namespace acme {
struct T {};
constexpr int process(const lib::vector<T> &) { return 1; }
}
constexpr int call() {
  lib::vector<acme::T> v{};
  return acme::process(v);
}
static_assert(call() == 1);
