#include "dep/dep.h"
namespace acme {
namespace detail {
constexpr int x = 1;
}
constexpr int g() { return detail::x; }
}
static_assert(acme::g() == 1);
