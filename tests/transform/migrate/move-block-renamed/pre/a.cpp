namespace legacy {
namespace sub {
constexpr int f() { return 1; }
}
constexpr int g() { return sub::f() + 1; }
}
static_assert(legacy::sub::f() == 1);
static_assert(legacy::g() == 2);
