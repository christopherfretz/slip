namespace other { enum E { acme = 1 }; }
using enum other::E;
namespace legacy { constexpr int g() { return 2; } }
constexpr int v() { return acme; }
constexpr bool zz_check_0 = v() == 1;
