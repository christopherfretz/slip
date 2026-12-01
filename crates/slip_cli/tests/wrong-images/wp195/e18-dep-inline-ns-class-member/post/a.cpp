#include "dep/a.h"
constexpr int h(long) { return 1; }
namespace acme { struct S { static constexpr int m() { return h(1); } }; }
static_assert(acme::S::m() == 1);
