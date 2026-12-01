namespace other { enum E { v2 = 1 }; }
namespace acme { using enum other::E; constexpr int u() { return v2; } }
static_assert(acme::u() == 1);
namespace acme { namespace v2 { constexpr int g() { return 2; } } }
