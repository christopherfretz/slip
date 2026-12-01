#include "dep/a.h"
constexpr int h(long) { return 1; }
namespace legacy { constexpr int m() { return h(1); } }
constexpr bool zz_check_0 = legacy::m() == 1;
