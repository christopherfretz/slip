namespace legacy { namespace det { namespace a { } } using namespace det; }
namespace acme { namespace det { namespace a { constexpr int f() { return 1; } } } }
static_assert(acme::det::a::f() == 1);
