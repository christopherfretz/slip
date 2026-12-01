namespace other { struct S {}; constexpr int v2(S) { return 1; } }
namespace acme { constexpr int u() { return v2(other::S{}); } }
namespace acme { namespace v2 { constexpr int g() { return 2; } } }
namespace acme { constexpr int w() { return v2(other::S{}); } }
constexpr bool zz_check_0 = acme::w() == 1;
