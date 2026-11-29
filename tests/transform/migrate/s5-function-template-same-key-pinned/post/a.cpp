#include "dep/dep.h"
namespace legacy {
template <class T>
constexpr int pick(const T &) {
  return 1;
}
} namespace acme {
constexpr int other() { return 5; }
}
static_assert(legacy::pick(0) == 1);
static_assert(acme::other() == 5);
static_assert(acme::pick(0) == 100);
