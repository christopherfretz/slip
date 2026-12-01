#include "dep/a.h"
constexpr int h(long) { return 1; }
namespace acme { constexpr int m() { return h(1); } }
static_assert(acme::m() == 1);
