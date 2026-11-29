#include "dep/dep.h"
constexpr int helper() { return 1; }
namespace acme {
constexpr int g() { return ::helper(); }
}
static_assert(acme::g() == 1);
