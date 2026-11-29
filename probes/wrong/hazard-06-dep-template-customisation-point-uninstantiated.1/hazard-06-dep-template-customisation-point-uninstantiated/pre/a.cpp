#include "dep/dep.h"
namespace acme {
constexpr int hash_value(const legacy::Dep &d) { return d.v * 2; }
constexpr int mover() { return 1; }
}
static_assert(legacy::hash_value(legacy::Dep{5}) == 10);
static_assert(acme::mover() == 1);
