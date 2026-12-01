#include "dep/a.h"
constexpr int h(long) { return 1; }
namespace legacy { struct S { static constexpr int m() { return h(1); } }; }
static_assert(legacy::S::m() == 1);
