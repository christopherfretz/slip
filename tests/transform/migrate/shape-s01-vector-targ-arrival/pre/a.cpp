#include "dep/dep.h"
namespace legacy {
struct T {};
constexpr int process(const lib::vector<T> &) { return 1; }
}
constexpr int call() {
  lib::vector<legacy::T> v{};
  return process(v);
}
static_assert(call() == 1);
