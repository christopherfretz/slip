namespace sub2 { constexpr int y = 99; }
namespace legacy { namespace det { namespace sub2 { constexpr int y = 6; } } }
namespace legacy { using namespace ::legacy::det; constexpr int m = 1; }
namespace legacy { namespace S = sub2; constexpr int f() { return S::y; } }
constexpr bool zz_check_0 = legacy::f() == 6;
