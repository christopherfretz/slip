#include "dep/a.h"
constexpr int h(long) { return 1; }
namespace legacy { struct S { static constexpr int m() { return h(1); } }; }
constexpr bool zz_check_0 = legacy::S::m() == 1;
