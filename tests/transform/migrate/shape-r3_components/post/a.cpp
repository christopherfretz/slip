#include "dep/other_acme.h"
namespace acme {
constexpr int X = 1;
}
namespace other {
constexpr int g() { return ::acme::X; }
static_assert(g() == 1);
}
