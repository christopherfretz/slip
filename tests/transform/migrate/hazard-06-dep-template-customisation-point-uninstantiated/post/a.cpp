#include "dep/dep.h"
namespace legacy {
constexpr int hash_value(const Dep &d) { return d.v * 2; }
} namespace acme {
constexpr int mover() { return 1; }
}
static_assert(legacy::hash_value(legacy::Dep{5}) == 10);
static_assert(acme::mover() == 1);
