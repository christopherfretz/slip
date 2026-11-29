#include "dep/dep.h"
namespace legacy {
constexpr int f(int x) { return x + 1; }
} namespace acme {
constexpr int other() { return 5; }
}
static_assert(legacy::f(3) == 4);
static_assert(acme::other() == 5);
static_assert(acme::f == 10);
