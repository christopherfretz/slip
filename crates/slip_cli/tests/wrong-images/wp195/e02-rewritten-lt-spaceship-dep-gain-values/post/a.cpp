#include <compare>
#include "dep/d.h"
namespace acme { struct P { int v; }; constexpr std::strong_ordering operator<=>(const P& a, const P& b) { return a.v <=> b.v; } }
constexpr bool k() { return acme::P{1} < acme::P{2}; }
constexpr bool zz_check_0 = k();
