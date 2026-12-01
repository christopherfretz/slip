namespace other { struct K {}; }
namespace legacy { namespace det { constexpr int s(other::K) { return 1; } } }
namespace legacy { using namespace det; constexpr int f() { return s(other::K{}); } }
constexpr bool zz_check_0 = legacy::f() == 1;
