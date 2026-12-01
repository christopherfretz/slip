namespace other { namespace in { constexpr int y = 1; } }
namespace sub { namespace in { constexpr int y = 2; } }
namespace A = ::sub;
namespace legacy { namespace A = ::other; constexpr int m = 0; }
namespace legacy { namespace inner { constexpr int s() { using namespace A::in; return y; } } }
constexpr bool zz_check_0 = legacy::inner::s() == 1;
