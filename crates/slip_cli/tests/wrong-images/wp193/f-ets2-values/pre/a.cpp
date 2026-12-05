namespace other { void f(struct acme *); struct acme { static constexpr int g() { return 1; } }; }
using namespace other;
namespace legacy { constexpr int g() { return 2; } }
constexpr bool zz_check_0 = acme::g() == 1;
