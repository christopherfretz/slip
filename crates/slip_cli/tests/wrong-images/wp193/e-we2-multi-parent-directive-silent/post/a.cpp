#include "dep/o.h"
namespace acme::v2 {
constexpr int g() { return 2; }
}
constexpr int u() { return acme::v2::g(); }
static_assert(u() == 1);
