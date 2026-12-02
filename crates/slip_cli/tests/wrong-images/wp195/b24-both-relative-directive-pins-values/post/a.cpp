namespace other { struct K {}; }
namespace legacy { namespace det { constexpr int s(other::K) { return 1; } } }
namespace acme { using namespace det; constexpr int f() { return legacy::det::s(other::K{}); } }
constexpr bool zz_check_0 = acme::f() == 1;
