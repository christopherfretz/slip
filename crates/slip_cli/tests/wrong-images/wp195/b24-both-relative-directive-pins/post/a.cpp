namespace other { struct K {}; }
namespace legacy { namespace det { constexpr int s(other::K) { return 1; } } }
namespace acme { using namespace det; constexpr int f() { return legacy::det::s(other::K{}); } }
static_assert(acme::f() == 1);
