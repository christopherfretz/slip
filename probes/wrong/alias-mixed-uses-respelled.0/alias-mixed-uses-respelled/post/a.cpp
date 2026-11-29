#include "dep/dep.h"
namespace acme {
namespace sub {
constexpr int Mine = 2;
}
}
namespace L = acme::sub;
static_assert(L::Dep + L::Mine == 3);
