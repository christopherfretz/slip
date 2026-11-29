#include "dep/acme_sub.h"
constexpr int log(double) { return 1; }
namespace acme {
namespace sub {
constexpr int g() { return ::log(1.5); }
static_assert(g() == 1);
}
}
