#include "dep/a.h"
constexpr int h(long) { return 1; }
namespace legacy { constexpr int m() { return h(1); } }
static_assert(legacy::m() == 1);
