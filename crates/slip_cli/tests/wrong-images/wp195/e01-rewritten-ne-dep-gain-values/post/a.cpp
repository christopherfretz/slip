#include "dep/d.h"
namespace acme { struct P { int v; }; constexpr bool operator==(const P& a, const P& b) { return a.v == b.v; } }
constexpr bool k() { return acme::P{1} != acme::P{1}; }
constexpr bool zz_check_0 = !k();
