#include "dep/dep.h"
namespace legacy {
namespace sub {
constexpr int Mine = 2;
}
}
namespace L = legacy::sub;
static_assert(L::Dep + L::Mine == 3);
