#include "dep/dep.h"
namespace legacy {
struct T {};
constexpr int process(const lib::Vec<T> &) { return 1; }
}
constexpr int call() {
  lib::Vec<legacy::T> v{};
  return process(v);
}
static_assert(call() == 1);
