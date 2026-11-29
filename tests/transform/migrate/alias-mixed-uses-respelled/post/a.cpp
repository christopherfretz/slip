#include "dep/dep.h"
namespace acme {
namespace sub {
constexpr int Mine = 2;
}
}
namespace L = legacy::sub;
static_assert(L::Dep + acme::sub::Mine == 3);
