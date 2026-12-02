#include "dep/a.h"
constexpr int h(long) { return 1; }
namespace acme { constexpr int m() { return h(1); } }
constexpr bool zz_check_0 = acme::m() == 1;
