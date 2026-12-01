namespace legacy { namespace det { constexpr int s = 1; } }
namespace acme { namespace det { constexpr int m = 2; } }
namespace acme {
using namespace det;
constexpr int f() { return s + acme::det::m * 10; }
}
namespace user { using namespace legacy::det; constexpr int g() { return s + acme::det::m * 10; } }
constexpr bool zz_check_0 = acme::f() == 21;
constexpr bool zz_check_1 = user::g() == 21;
