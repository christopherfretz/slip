namespace other { constexpr int f(int) { return 1; } }
namespace other2 { using other::f; }
namespace other { constexpr int f(double) { return 2; } }
namespace acme { constexpr int g() { return other::f(1.0); } }
namespace stays { constexpr int h() { return other::f(1.0); } }
constexpr bool zz_check_0 = acme::g() == 1;
constexpr bool zz_check_1 = stays::h() == 1;
