namespace acme {
namespace sub {
constexpr int f() { return 1; }
}
constexpr int g() { return sub::f() + 1; }
}
static_assert(acme::sub::f() == 1);
static_assert(acme::g() == 2);
