namespace legacy { namespace det { constexpr int s = 1; } }
namespace legacy { namespace det { constexpr int m = 2; } }
namespace legacy {
using namespace det;
constexpr int f() { return s + m * 10; }
}
namespace user { using namespace legacy::det; constexpr int g() { return s + m * 10; } }
static_assert(legacy::f() == 21);
static_assert(user::g() == 21);
