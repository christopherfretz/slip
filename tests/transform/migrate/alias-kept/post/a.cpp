#include "dep/dep.h"
namespace acme {
constexpr int other = 4;
}
namespace L = legacy::sub;
static_assert(L::Dep == 3);
static_assert(acme::other == 4);
