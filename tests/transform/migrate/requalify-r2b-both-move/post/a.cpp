constexpr int extern_v = 2;
namespace acme {
constexpr int x = 7;
constexpr int f() { return x + extern_v; }
}
static_assert(acme::f() == 9);
