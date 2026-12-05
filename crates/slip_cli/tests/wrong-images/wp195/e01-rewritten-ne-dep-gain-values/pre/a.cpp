#include "dep/d.h"
namespace legacy { struct P { int v; }; constexpr bool operator==(const P& a, const P& b) { return a.v == b.v; } }
constexpr bool k() { return legacy::P{1} != legacy::P{1}; }
constexpr bool zz_check_0 = !k();
