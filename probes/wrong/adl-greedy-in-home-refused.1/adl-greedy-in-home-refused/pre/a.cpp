#include "dep/dep.h"
namespace acme {
struct T {};
constexpr int process(const lib::Vec<T> &) { return 1; }
}
constexpr int call() {
  lib::Vec<acme::T> v{};
  return acme::process(v);
}
static_assert(call() == 1);
