namespace other { enum E { acme = 1 }; }
using enum other::E;
namespace acme { constexpr int g() { return 2; } }
constexpr int v() { return acme; }
static_assert(v() == 1);
