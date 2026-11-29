#include "dep/dep.h"
namespace legacy {
constexpr int other = 4;
}
namespace L = legacy::sub;
static_assert(L::Dep == 3);
static_assert(legacy::other == 4);
