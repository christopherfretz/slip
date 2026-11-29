#include "dep/dep.h"
namespace legacy {
namespace detail {
constexpr int x = 1;
}
constexpr int g() { return detail::x; }
}
static_assert(legacy::g() == 1);
