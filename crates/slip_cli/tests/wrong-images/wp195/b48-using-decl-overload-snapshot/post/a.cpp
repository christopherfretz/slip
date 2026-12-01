namespace other { constexpr int f(int) { return 1; } }
namespace other2 { using other::f; }
namespace other { constexpr int f(double) { return 2; } }
namespace acme { constexpr int g() { return other::f(1.0); } }
namespace stays { constexpr int h() { return other::f(1.0); } }
static_assert(acme::g() == 1);
static_assert(stays::h() == 1);
