#include "dep/dep.h"
namespace legacy {
constexpr int hook(const Dep &d) { return d.v + 1; }
constexpr int other() { return 5; }
}
static_assert(dep::call(legacy::Dep{6}) == 7);
static_assert(legacy::other() == 5);
