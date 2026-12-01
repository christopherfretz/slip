namespace sub { namespace in { constexpr int y = 1; } }
namespace legacy { namespace sub { namespace in { constexpr int y = 2; } } }
namespace acme { constexpr int g() { using namespace sub::in; return y; } }
static_assert(acme::g() == 1);
