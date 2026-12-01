namespace other { struct S {}; constexpr int acme(S) { return 1; } }
namespace legacy { constexpr int g() { return 2; } }
constexpr int v() { return acme(other::S{}); }
static_assert(v() == 1);
