#include "dep/dep.h"
namespace acme {
constexpr int hook(const legacy::Dep &d) { return d.v + 1; }
constexpr int other() { return 5; }
}
static_assert(dep::call(legacy::Dep{6}) == 7);
static_assert(acme::other() == 5);
