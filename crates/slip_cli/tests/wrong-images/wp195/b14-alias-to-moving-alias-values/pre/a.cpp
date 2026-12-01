namespace A { constexpr int y = 99; }
namespace legacy { namespace sub { constexpr int y = 6; } }
namespace legacy { namespace A = sub; constexpr int m = 1; }
namespace legacy { constexpr int f() { namespace B = A; return B::y; } }
constexpr bool zz_check_0 = legacy::f() == 6;
