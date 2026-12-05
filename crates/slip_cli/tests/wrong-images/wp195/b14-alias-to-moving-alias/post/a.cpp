namespace A { constexpr int y = 99; }
namespace legacy { namespace sub { constexpr int y = 6; } }
namespace acme { namespace A = sub; constexpr int m = 1; }
namespace legacy { constexpr int f() { namespace B = A; return legacy::sub::y; } }
static_assert(legacy::f() == 6);
