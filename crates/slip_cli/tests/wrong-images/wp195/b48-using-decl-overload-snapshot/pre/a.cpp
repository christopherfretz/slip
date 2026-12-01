namespace other { constexpr int f(int) { return 1; } }
namespace other2 { using other::f; }
namespace other { constexpr int f(double) { return 2; } }
namespace legacy { constexpr int g() { return other2::f(1.0); } }
namespace stays { constexpr int h() { return other2::f(1.0); } }
static_assert(legacy::g() == 1);
static_assert(stays::h() == 1);
